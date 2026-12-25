//! The bar goes round: something happens, what follows from it is settled, and what changed is drawn.
use super::bar::*;
use super::core::{wait, Clock, Hypr, Post};
use crate::screen::draw::*;
use super::logic;
use crate::screen::text::{font_for, Kind, Text};
use super::ui::*;
use super::view::{Foot, Geo};
use crate::screen::wl::{around, Cursor, Event, Id, Keys, Layer, Spec, Wl};
use crate::chrome::bridge::Bridge;
use crate::{env, folder};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIGNS: &[u8] = include_bytes!("../screen/icons.ttf");
pub const BAR: Id = ("vanta", 0);
const RIM: Id = ("divider", 10);
/// The time on the wall of this computer.
fn wall() -> logic::Moment {
    let mut t = unsafe { std::mem::zeroed::<libc::tm>() };
    let now = (now() / 1000.0) as libc::time_t;
    unsafe { libc::localtime_r(&now, &mut t) };
    logic::Moment { year: t.tm_year as i64 + 1900, month: t.tm_mon as usize, day: t.tm_mday as usize, weekday: t.tm_wday as usize, hour: t.tm_hour as usize, minute: t.tm_min as usize, second: t.tm_sec as usize }
}

pub fn run(bridge: Arc<Bridge>) -> Result<String, String> {
    let wl = Wl::open()?;
    let post: Post<Bar> = Post::open().map_err(|e| e.to_string())?;
    let mail = post.mail.clone();
    wl.inner.register(&Bar::shortcut_names());
    // What the light, the keys, the old icons and the clipboard say comes here.
    let ears = mail.clone();
    crate::hear(Box::new(move |v| { ears.send(move |b: &mut Bar| b.heard_system(v)); }));
    let system: &'static crate::system::machine::System = Box::leak(Box::new(crate::system::machine::System::new()));
    let personal = env("VANTA_PERSONAL_PROFILE").as_deref() == Some("1");
    let mut b = Bar::new(wl, mail, system, personal);
    b.bridge = Some(bridge.clone());
    b.recall_session();
    b.habits = std::fs::read_to_string(b.habits_file()).map(|t| super::guess::Habits::read(&t)).unwrap_or_default();
    b.apps = Rc::new(super::apps::list());
    system.watch();
    if crate::system::tray::x11_runs() {
        b.x11.start()
    }
    listen_bridge(bridge, &b);
    if personal {
        clips(&b)
    }
    orders(&b);
    b.clock.restart(T::Heart, 0);
    b.clock.restart(T::Tick, 0);
    b.clock.restart(T::Warm(0), 1500);
    // Known before the first letter: Enter can come right after it.
    b.read_lists();
    b.spare_rule();
    b.calm();
    if super::core::come_first() {
        b.nice = None
    }
    b.go(&mut { post })
}
/// What Chrome says, each time it changes.
fn listen_bridge(bridge: Arc<Bridge>, b: &Bar) {
    let mail = b.mail.clone();
    let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
        let (mut since, mut online) = (-1, None);
        loop {
            let (revision, told) = bridge.next(since);
            if revision == since && online == told["online"].as_bool() {
                continue;
            }
            (since, online) = (revision, told["online"].as_bool());
            if !mail.send(move |b| b.told(told)) {
                return;
            }
            // Several pieces of news in a row make one.
            std::thread::sleep(Duration::from_millis(5))
        }
    });
}
fn clips(b: &Bar) {
    let (mail, me) = (b.mail.clone(), b.me());
    let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
        use std::io::BufRead;
        use std::os::unix::process::CommandExt;
        let mut c = std::process::Command::new(me);
        c.args(["clip", "watch"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).process_group(0);
        let Ok(mut run) = c.spawn() else { return };
        for l in std::io::BufReader::new(run.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&l) {
                if !mail.send(move |b| b.clip_read(&v)) { break }
            }
        }
        let _ = run.kill();
        let _ = run.wait();
    });
}
pub fn door() -> std::path::PathBuf {
    std::path::PathBuf::from(env("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into())).join(format!("vanta-bar-{}", env("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default()))
}
/// Orders of other programs (`vanta …`): one line, answered "ok" or "no".
fn orders(b: &Bar) {
    use std::io::{BufRead, Write};
    let (mail, place) = (b.mail.clone(), door());
    let _ = std::fs::remove_file(&place);
    let Ok(door) = std::os::unix::net::UnixListener::bind(&place) else { return eprintln!("{}: no orders", place.display()) };
    let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
        for visit in door.incoming().flatten() {
            let _ = visit.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = String::new();
            if std::io::BufReader::new(std::io::Read::take(&visit, 16384)).read_line(&mut line).is_err() {
                continue;
            }
            let ok = mail.send(move |b| {
                let (word, more) = line.trim_end_matches('\n').split_once(' ').unwrap_or((line.trim_end(), ""));
                let ok = b.order(word, more);
                let _ = (&visit).write_all(if ok { b"ok\n" } else { b"no\n" });
            });
            if !ok { return }
        }
    });
}

/// Seconds of processor this thread has taken.
fn own_time() -> f64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

impl Bar {
    fn new(wl: Wl, mail: super::core::Mail<Bar>, system: &'static crate::system::machine::System, personal: bool) -> Bar {
        let sounds = super::pulse::Sounds::open(&mail);
        let (session_bus, system_bus) = (super::session::open(&mail), super::power::open(&mail));
        Bar {
            wl, sounds, session_bus, system_bus, system, personal, lamps: system.orders(),
            text: RefCell::new(Text::new(SIGNS)),
            hypr: Hypr::open(),
            clock: Clock::default(),
            later: Vec::new(),
            bridge: None,
            session: env("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default(),
            memory: folder("XDG_STATE_HOME", ".local/state").join("vanta/session.json"),
            nice: env("VANTA_NICE"),
            geo: Geo { foot: Foot::default(), ..Geo::default() },
            over: Hover::default(),
            faces: HashMap::new(),
            x11: crate::system::tray::Tray::default(),
            entries: Vec::new(),
            moment: wall(),
            tabs: Vec::new(), popups: Vec::new(), windows: Vec::new(), windows_text: String::new(), map: HashMap::new(), order: Vec::new(), all: Vec::new(), items: Vec::new(),
            online: false, settings_loaded: false, workspaces: Vec::new(), used: HashMap::new(),
            expanded: true, width: 240.0, sizing: false, filled: false, filled_back: String::new(), cleared: false, edge_wanted: 240.0, width_before: 240.0,
            room_given: 0.0, room_refused: false, room_asked: 0.0, room_late: false, numbers: false, held_since: 0.0, scroll: 0.0, glue_scroll: 0.0,
            gap_at: String::new(), gap_count: 0, spaces: Vec::new(), space: String::new(), home_of: HashMap::new(), recent: Vec::new(), last_active: String::new(), blank: false, seen: Vec::new(), walk: None,
            stepped: String::new(), locked: Default::default(), old_pins: Vec::new(), brought: HashMap::new(), closed: Vec::new(),
            waiting: Vec::new(), placed: HashMap::new(), known: Default::default(), starting: false, start_wait: 0, closing: false, soon: false, pairs: Vec::new(), refloat: Vec::new(), relow: Vec::new(), wanted: String::new(), pending: String::new(),
            detaching: None, turned: Default::default(), settling: 0.0, fit_late: false, grid_tried: String::new(), last_float: String::new(), over_bar: HashMap::new(), welcomed: Default::default(), pushed: HashMap::new(), grab: None, grab_asked: false,
            lows: HashMap::new(), low_key: String::new(), low_spot: 0, low_pulled: false, low_tabs: Default::default(), low_placed: HashMap::new(), low_back: HashMap::new(), low_floor: HashMap::new(), low_asked: HashMap::new(), low_read: HashMap::new(), low_reading: false, low_watch: 0,
            asked_shape: HashMap::new(), stack_held: None, held: Vec::new(), held_lines: Vec::new(), held_bar: None, held_edges: HashMap::new(), cross_held: None, lit_lines: Vec::new(), settled_left: 0,
            drag: None, drag_at: (0.0, 0.0), drag_out: None, drop_index: 0, drop_mark: None, drop_out: false, over_key: String::new(), merge_key: String::new(), over_space: String::new(), over_low: false, low_index: 0, low_mark: None,
            page: "", came_from: "", paged: false, editing: false, new_tab: false, listing: false, naming: None, query: String::new(), choice: 0, choices: Vec::new(), choices_of: String::new(), habits: Default::default(), apps: Rc::default(),
            usual: env("VANTA_APPS_JSON").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
            past: Default::default(), hints: Vec::new(), projects: Vec::new(), files: Vec::new(), files_busy: false, talk: None, talk_shown: false, asking: false, fold_back: false, clicked_away: false, opening: None, draft: None, spares: Vec::new(), airing: Vec::new(), said: Vec::new(), aired: Default::default(), hushed: Default::default(), taken: None, taking: false,
            options: String::new(), menu: None, pending_power: String::new(),
            players: Vec::new(), streams: Vec::new(), heard: HashMap::new(), heard_rest: Vec::new(), decks: Default::default(), asked_sound: HashMap::new(), sound_next: None, unseen: None, left: Vec::new(), flashed: "",
            kelvin: 6500, light: None, key_light: None, status: (false, false, None, false, false), terminal_ready: false, recording: None, screens: Vec::new(), clips: Vec::new(), format: "HH:mm  ddd d MMM".into(),
            battery: Default::default(), warned: 100, shortcuts: Vec::new(), notes: Vec::new(), fresh: Vec::new(), quiet: false, tray: Vec::new(), old_tray: Vec::new(), menu_due: 0.0, menus: Default::default(), active_message: String::new(),
            icons: RefCell::default(), pages: Default::default(), before: Before::default(), times: (0.0, 0.0), gone: false, mail,
        }
    }
    /// Light, keys and old icons.
    fn heard_system(&mut self, v: Value) {
        if let Some(all) = v["tray"].as_array() {
            self.old_tray = all.iter().map(|i| (i["id"].as_u64().unwrap_or(0) as u32, i["icon"].as_str().unwrap_or("").to_string())).collect()
        }
        if let Some(l) = v["light"].as_i64() {
            self.light = Some(l)
        }
        if let Some(value) = v["keys"]["value"].as_i64() {
            self.key_light = Some((value, v["keys"]["max"].as_i64().unwrap_or(1).max(1)))
        }
    }

    fn go(&mut self, post: &mut Post<Bar>) -> Result<String, String> {
        // For the measures: says which turns were longer than this many milliseconds, and where.
        let slow = env("VANTA_SLOW").and_then(|s| s.parse::<f64>().ok());
        loop {
            self.wl.flush();
            let next = [self.clock.next(), self.wl.inner.due(), self.wl.inner.repeat_due()].into_iter().flatten().min();
            let read = wait(self.wl.fd(), &self.hypr, post, next);
            let from = Instant::now();
            let spent = own_time();
            let mut some = false;
            self.wl.inner.repeat();
            self.wl.inner.wake();
            // The one that took the longest, by its name.
            let mut worst = (0.0, String::new());
            let mut mark = Instant::now();
            let mut told = |name: &dyn Fn() -> String| if slow.is_some() {
                let t = mark.elapsed().as_secs_f64() * 1e3;
                if t > worst.0 { worst = (t, name()) }
                mark = Instant::now()
            };
            let events = self.wl.listen(read);
            told(&|| "screen".into());
            for e in events {
                some = true;
                let name = if slow.is_some() { format!("{e:?}") } else { String::new() };
                self.event(e);
                told(&|| name.clone())
            }
            for f in post.take() {
                some = true;
                f(self);
                told(&|| "work".into())
            }
            for l in self.hypr.news() {
                some = true;
                self.heard_news(&l);
                told(&|| l.split('>').next().unwrap_or("").into())
            }
            for (done, text) in self.hypr.answers() {
                some = true;
                done(self, &text);
                told(&|| format!("answer {}", text.len()))
            }
            while let Some(t) = self.clock.due() {
                some = true;
                if t == T::Tick { self.tick() } else { self.time(t) }
                told(&|| format!("{t:?}"))
            }
            if self.gone {
                self.keep();
                let _ = std::fs::remove_file(door());
                return Ok(String::new());
            }
            let heard = from.elapsed();
            if some {
                self.calm()
            }
            if let Some(most) = slow {
                let (all, heard) = (from.elapsed().as_secs_f64() * 1e3, heard.as_secs_f64() * 1e3);
                if all > most { eprintln!("slow: {all:.2} ms (own {:.2}, heard {heard:.2}: {} {:.2}, followed {:.2}, drawn {:.2}: memory {:.2} paint {:.2})", (own_time() - spent) * 1e3, worst.1, worst.0, self.times.0 * 1e3, self.times.1 * 1e3, self.wl.inner.spent.0, self.wl.inner.spent.1) }
                self.wl.inner.spent = (0.0, 0.0)
            }
        }
    }
    fn tick(&mut self) {
        self.moment = wall();
        let bare: String = self.format.split('\'').step_by(2).collect();
        let left = 1000 - (now() as u64 % 1000);
        self.clock.restart(T::Tick, left + if bare.contains('s') || self.page == "clock" { 0 } else { (59 - self.moment.second.min(59) as u64) * 1000 })
    }

    // ---- What follows from a change ------------------------------------------------------------
    fn look(&self) -> Before {
        let front = self.low_front();
        Before {
            active_row: self.active_row(), options: self.options.clone(), spaces: self.spaces.clone(), expanded: self.expanded,
            focused: self.focused().map_or(String::new(), |f| f.address.clone()), page: self.page, needs: self.needs(), room: self.room(), narrow: self.geo.narrow,
            sizing: self.sizing, pulled: self.low_pulled, front: front.map_or(String::new(), |i| i.key), low_key: self.low_key.clone(), spots: self.geo.spots.clone(),
            choosing: self.choosing(), query: self.query.clone(), charge: (self.battery.charge(), self.battery.unplugged), x11: self.windows.iter().any(|w| w.x11), tabs: self.tabs.len(), levels: self.levels_shown(), format: self.format.clone(),
            unseen: if self.online && !self.starting { logic::tuckable(&self.all, &self.tabs) } else { None },
            lonely: if self.online && !self.starting { logic::lonely(&self.all, &self.tabs) } else { Vec::new() },
        }
    }
    /// Something is typed in the bar, or a panel is open.
    pub fn needs(&self) -> bool {
        self.editing || !self.page.is_empty()
    }
    pub fn calm(&mut self) {
        let from = Instant::now();
        // However its field was left, a new tab in which nothing was chosen goes away.
        if self.draft.as_deref() == Some("") && !self.editing && self.over.held.is_none() {
            self.drop_draft()
        }
        for turn in 0.. {
            for (_, f) in std::mem::take(&mut self.later) {
                f(self)
            }
            self.measure();
            let now = self.look();
            if now == self.before && self.later.is_empty() || turn > 12 {
                break;
            }
            let was = std::mem::replace(&mut self.before, now.clone());
            self.follow_up(&was, &now)
        }
        self.make_choices();
        self.low_reads();
        let followed = from.elapsed().as_secs_f64();
        self.show_all();
        self.times = (followed, from.elapsed().as_secs_f64() - followed)
    }
    fn follow_up(&mut self, was: &Before, now: &Before) {
        if was.spaces != now.spaces {
            self.spaces_changed()
        }
        if was.active_row != now.active_row || was.options != now.options && !now.options.is_empty() {
            self.clock.restart(T::InSight, 50)
        }
        if was.tabs != now.tabs && self.starting && self.online && now.tabs > 0 {
            self.clock.restart(T::Calm, 5000)
        }
        // (a panel opened from a new tab brings back the page of before, and stays)
        if was.focused != now.focused && was.page == now.page && !self.page.is_empty() && !now.focused.is_empty() {
            self.drop_page()
        }
        if was.page != now.page {
            if was.page == "bluetooth" { self.blue_quiet() }
            self.pending_power.clear();
            if !now.page.is_empty() { self.paged = true }
            self.tick()
        } else if was.format != now.format {
            self.tick()
        }
        if was.query != now.query {
            self.query_changed()
        }
        if was.choosing != now.choosing {
            self.pages.scroll.remove("results");
            self.choosing_changed()
        }
        if was.needs != now.needs {
            self.taking = now.needs;
            if now.needs { self.clock.restart(T::Taken, 150) }
        }
        if was.narrow != now.narrow && self.wl.inner.size(BAR).is_some() {
            if now.narrow > self.room_given { self.clock.start(T::RoomSoon, 25) } else { self.give_room() }
            self.settled()
        }
        if was.room != now.room {
            self.clock.restart(T::PushSoon, 60)
        }
        if was.low_key != now.low_key {
            self.note()
        }
        if was.front != now.front {
            if let Some(n) = self.glued().iter().position(|i| i.key == now.front) {
                self.low_spot = n;
                self.low_key = now.front.clone()
            }
        }
        if was.front != now.front || was.spots != now.spots || was.expanded != now.expanded || was.focused != now.focused || was.sizing != now.sizing || was.pulled != now.pulled {
            self.clock.start(T::LowSoon, 16)
        }
        if was.charge != now.charge {
            self.watch_battery()
        }
        if was.unseen != now.unseen {
            self.unseen = now.unseen;
            if now.unseen.is_some() { self.clock.restart(T::Tuck, 5000) } else { self.clock.stop(T::Tuck) }
        }
        if was.lonely != now.lonely {
            let was = std::mem::take(&mut self.left);
            self.left = now.lonely.iter().map(|id| was.iter().find(|l| l.0 == *id).copied().unwrap_or((*id, Instant::now()))).collect();
            self.left_next()
        }
        if now.x11 && !was.x11 {
            self.x11.start()
        }
        if was.levels && !now.levels {
            (self.over.kept, self.over.near) = (false, false)
        }
    }

    // ---- The pointer and the keys ----------------------------------------------------------------
    fn event(&mut self, e: Event) {
        match e {
            Event::Draw => {}
            Event::Move { on, x, y } => {
                if self.over.quick && self.over.held_on != Some(on) {
                    return;
                }
                self.over.far = false;
                self.moved(on, x, y)
            }
            Event::Leave(on) => {
                if self.over.quick && self.over.held_on == Some(on) {
                    self.over.far = true;
                    self.clock.restart(T::Follow, 1);
                    return;
                }
                if self.over.on == Some(on) {
                    self.over.on = None
                }
                self.point()
            }
            Event::Button { on, button, down, x, y } => {
                self.over.at = self.dots(on, x, y);
                self.over.on = Some(on);
                self.point();
                if down { self.press(button) } else if !self.over.quick { self.release(button) }
            }
            Event::Wheel { on, up, by } => {
                self.over.on = Some(on);
                let (x, y) = self.over.at;
                let Some(hits) = self.faces.get(&on) else { return };
                for h in hits.iter().rev().filter(|h| h.area.has(x, y)) {
                    if let Some(f) = h.wheel.clone() {
                        // (a wheel whose steps are not told in points)
                        return f(self, up, if by == 0.0 { if up { -45.0 } else { 45.0 } } else { by });
                    }
                    if matches!(h.act, Act::Solid) { return }
                }
            }
            Event::Key { sym, text, mods } => if self.needs() { self.typed(sym, &text, mods) },
            Event::Shortcut { name, down } => self.shortcut(&name, down),
            // Clicking anywhere else ends typing in the bar, and the click still reaches its window.
            Event::Cleared => if self.needs() && self.menu.is_none() { self.drop_page() },
            Event::Screens => self.give_room(),
            Event::Gone => self.gone = true,
        }
    }
    fn moved(&mut self, on: Id, x: f64, y: f64) {
        self.over.at = self.dots(on, x, y);
        self.over.on = Some(on);
        self.point();
        if let Some(Act::Pull(f) | Act::Both(f, _)) = self.over.held.as_ref().filter(|_| self.over.button == 1).map(|h| h.act.clone()) {
            let (x, y) = self.over.at;
            f(self, Pull::Move(x, y))
        }
    }
    /// A row was taken out of the bar after its page was opened: the pointer is read from the compositor, which gives it to the pages.
    pub fn follow_far(&mut self) {
        if !self.over.quick || !self.over.far {
            return;
        }
        self.clock.restart(T::Follow, 8);
        self.pointer(|b, x, y| if b.over.quick && b.over.far {
            let s = b.screen();
            b.moved(BAR, x - s.x, y - s.y)
        })
    }
    fn dots(&self, on: Id, x: f64, y: f64) -> (f64, f64) {
        let s = self.wl.inner.size(on).map_or(self.geo.scale, |s| s.1);
        (x * s, y * s)
    }
    /// What is under the pointer now.
    fn point(&mut self) {
        let mut names: Vec<Name> = Vec::new();
        let mut cursor = Cursor::Default;
        if let Some(hits) = self.over.on.and_then(|on| self.faces.get(&on)) {
            let (x, y) = self.over.at;
            for h in hits.iter().rev().filter(|h| h.area.has(x, y)) {
                if names.is_empty() { cursor = h.cursor }
                names.push(h.name);
                if matches!(h.act, Act::Solid) { break }
            }
        }
        // While something is held, only it answers.
        if let Some(h) = &self.over.held {
            cursor = h.cursor;
            match names.iter().position(|n| *n == h.name) { Some(n) => drop(names.drain(..n)), None => names.clear() }
        }
        let sash = |n: &[Name]| n.first().filter(|n| n.0 == "sash").copied();
        if sash(&names) != sash(&self.over.names) {
            self.over.sash = false;
            if sash(&names).is_some() { self.clock.restart(T::SashRest, 120) } else { self.clock.stop(T::SashRest) }
        }
        let knot = |n: &[Name]| n.first().filter(|n| n.0 == "knot").map(|n| n.1);
        if knot(&names) != knot(&self.over.names) && self.cross_held.is_none() {
            self.lit_lines = knot(&names).and_then(|n| self.crossings().get(n as usize).map(|c| c.keys.clone())).unwrap_or_default()
        }
        let levels = |n: &[Name]| n.iter().any(|n| n.0 == "levels" || n.0 == "levels-key") || self.levels_shown() && self.over.held.as_ref().is_some_and(|h| h.name.0 == "light" || h.name.0 == "loud");
        if levels(&names) != self.over.levels {
            self.over.levels = levels(&names);
            self.clock.restart(T::Levels, if self.over.levels { 120 } else { 350 })
        }
        let note = |n: &[Name]| n.iter().find(|n| n.0 == "note").map(|n| n.1 as u32);
        if let Some(id) = note(&self.over.names).filter(|id| note(&names) != Some(*id) && self.fresh.contains(id) && self.notes.iter().any(|n| n.id == *id && !n.urgent)) {
            self.clock.restart(T::NoteLife(id), 8000)
        }
        // Pages shown together light up together.
        let row = names.iter().find(|n| n.0 == "row").map(|n| n.1);
        self.over.view = row.and_then(|r| self.items.iter().find(|i| key(&i.key) == r)).and_then(|i| i.block_of());
        // The choices of a tab are left when the pointer is elsewhere for a while.
        if self.options.is_empty() || row == Some(key(&self.options)) { self.clock.stop(T::OptionsEnd) } else { self.clock.start(T::OptionsEnd, 1500) }
        self.over.names = names;
        self.wl.inner.point(cursor)
    }
    pub fn levels_rest(&mut self) {
        self.over.near = self.over.levels
    }
    fn press(&mut self, button: u8) {
        let Some(on) = self.over.on else { return };
        let (x, y) = self.over.at;
        if on.0 != "menu" {
            self.menu = None
        }
        if on == BAR {
            if y > self.geo.levels.bottom() as f64 && !self.over.names.iter().any(|n| n.0 == "levels") {
                (self.over.kept, self.over.near) = (false, false)
            }
            // A press outside of what is being typed, or under a panel, leaves it and still reaches what is under the pointer.
            if let Some(name) = self.pages.active {
                let own = self.over.names.first() == Some(&("field", key(name)));
                if !own && self.editing {
                    if self.page.is_empty() && !self.choosing() {
                        (self.paged, self.editing) = (true, false);
                        self.pages.blur()
                    } else if name.starts_with("num") || name.starts_with("zoom") {
                        self.typing_end()
                    }
                }
            }
            let sheet = self.geo.sheet;
            if !self.page.is_empty() && y > (sheet.bottom() + self.geo.gap) as f64 && y < self.geo.bottom as f64 {
                self.page = "";
                self.pages.blur();
                self.editing = false;
                self.show_all();
                self.point()
            }
        }
        if std::mem::take(&mut self.over.quick) {
            self.over.held = None;
            self.cancel_drag()
        }
        if self.over.held.is_some() {
            return;
        }
        let top = self.over.names.first().copied();
        let hit = self.faces.get(&on).and_then(|hits| hits.iter().rev().filter(|h| h.area.has(x, y)).find(|h| !matches!(h.act, Act::None))).cloned();
        let Some(h) = hit.filter(|h| Some(h.name) == top || !matches!(h.act, Act::Solid)) else { return };
        (self.over.button, self.over.value) = (button, None);
        let twice = self.over.last_click.is_some_and(|(n, at)| n == h.name && now() - at < 400.0);
        self.over.last_click = (button == 1).then(|| (h.name, if twice { 0.0 } else { now() }));
        let pull = if let Act::Pull(f) | Act::Both(f, _) = &h.act { Some(f.clone()).filter(|_| button == 1) } else { None };
        (self.over.held, self.over.held_on) = (Some(h), Some(on));
        if let Some(f) = pull {
            f(self, Pull::Down(x, y));
            if twice && self.over.held.as_ref().is_some_and(|h| h.name.0 != "level" && h.name.0 != "deck") {
                self.over.held = None;
                f(self, Pull::Twice)
            }
        }
    }
    pub fn release(&mut self, button: u8) {
        if self.over.held.is_some() && self.over.button != button {
            return;
        }
        if let Some(h) = self.over.held.take() {
            self.point();
            // (what is on it, or what was drawn again under the pointer, is something else)
            self.over.inside = self.over.names.first() == Some(&h.name) || matches!(h.act, Act::Both(..)) && self.over.names.contains(&h.name);
            match h.act {
                Act::Click(f) if self.over.inside => f(self, button),
                Act::Pull(f) if button == 1 => f(self, Pull::Up),
                Act::Both(f, _) if button == 1 => f(self, Pull::Up),
                Act::Both(_, f) if self.over.inside => f(self, button),
                _ => {}
            }
            self.over.value = None
        }
        if self.paged && self.page.is_empty() && !self.editing {
            self.end_edit()
        }
    }

    /// Once, when the bar has just started: every panel is drawn for nobody, one at a time, so that its first time is not slower than
    /// the next ones.
    pub fn warm(&mut self, n: u8) {
        const ALL: [&str; 10] = ["settings", "battery", "sound", "clock", "notes", "clipboard", "wifi", "bluetooth", "keys", "phone"];
        let Some(page) = ALL.get(n as usize) else { return self.wl.inner.ready(BAR, 3) };
        if self.page.is_empty() && self.over.held.is_none() && self.geo.inner > 0 {
            self.page = page;
            {
                let mut text = self.text.borrow_mut();
                let whole = rect(0, 0, self.geo.inner, self.geo.size.1);
                let mut u = Ui { c: Canvas { things: Vec::new(), clip: whole, text: &mut text, scale: self.geo.scale, reach: (-1, -1) }, hits: Vec::new(), bar: self, gap: self.geo.gap.max(1) };
                self.draw_panel(&mut u, whole);
                for t in std::mem::take(&mut u.c.things) {
                    if let Shape::Text { run, x, y, .. } = t.shape {
                        for l in &run.letters {
                            u.c.text.picture(l, run.style, Text::place(l, x, y).2);
                        }
                    }
                }
            }
            self.page = ""
        }
        self.clock.restart(T::Warm(n + 1), 60)
    }

    // ---- What is on the screen ----------------------------------------------------------------------
    fn show_all(&mut self) {
        // What is under the pointer may be something else once it is drawn.
        for turn in 0..4 {
            self.show_bar();
            self.show_others();
            let was = (self.over.names.clone(), self.over.view, self.lit_lines.clone());
            self.point();
            let tall = self.pages.seen_talk.get();
            let same = was == (self.over.names.clone(), self.over.view, self.lit_lines.clone()) && tall == self.pages.talk_tall;
            self.pages.talk_tall = tall;
            if same || turn == 3 { break }
        }
        self.text.borrow_mut().next();
        let missing = std::mem::take(&mut self.text.borrow_mut().missing);
        if std::mem::take(&mut self.text.borrow_mut().asks_mono) {
            self.mail.job(crate::screen::text::mono, |b: &mut Bar, f| b.text.borrow_mut().mono_is(f))
        }
        for c in missing {
            self.mail.job(move || font_for(c), move |b: &mut Bar, f| b.text.borrow_mut().found(c, f))
        }
        // The moment of what plays, and the line that fills under a held row.
        if self.items.iter().any(|i| self.deck_parts(i).is_some_and(|p| p.time) && (i.sound.as_ref().is_some_and(|s| s.playing == Some(true)) || self.heard.get(&i.key).and_then(|h| h.player.as_ref()).is_some_and(|p| p.playing))) || self.page == "sound" && self.heard_rest.iter().any(|h| h.player.as_ref().is_some_and(|p| p.playing && p.length > 0.0)) {
            self.clock.start(T::DeckTick, 1000)
        }
        if !self.over_key.is_empty() && self.merge_key != self.over_key {
            if !self.clock.on(T::Filling) && self.over.fills != self.over_key {
                self.over.since = now();
                self.over.fills = self.over_key.clone()
            }
            self.clock.start(T::Filling, 16)
        } else if self.over_key.is_empty() {
            self.over.fills.clear()
        }
        if !self.notes.is_empty() {
            // How long ago they came.
            self.clock.start(T::Ages, 60000)
        }
        let grab = self.needs() && !self.taking && self.menu.is_none();
        self.wl.inner.hold(if grab { &[BAR] } else { &[] })
    }
    fn face(&mut self, id: Id, spec: Option<Spec>, draw: impl FnOnce(&Bar, &mut Ui, Rect)) {
        self.wl.inner.set(id, spec.as_ref());
        let Some((size, scale)) = spec.and_then(|_| self.wl.inner.size(id)) else {
            self.faces.remove(&id);
            return;
        };
        let whole = rect(0, 0, size.0, size.1);
        let mut text = self.text.borrow_mut();
        let mut u = Ui { c: Canvas { things: Vec::with_capacity(256), clip: whole, text: &mut text, scale, reach: if id == BAR { (self.geo.inner, self.geo.size.0 - self.geo.gap) } else { (-1, -1) } }, hits: Vec::with_capacity(96), bar: self, gap: self.geo.gap.max(1) };
        draw(self, &mut u, whole);
        let (things, hits) = (u.c.things, u.hits);
        self.wl.inner.show(id, &things, &mut text);
        drop(text);
        self.faces.insert(id, hits);
    }
    fn spec(&self, layer: Layer, x: f64, y: f64, w: f64, h: f64) -> Spec {
        Spec { layer, x: x.round() as i32, y: y.round() as i32, w: w.round() as i32, h: h.round() as i32, keys: Keys::None, exclusive: -1, input: None, screen: self.screen().name }
    }
    fn show_bar(&mut self) {
        for _ in 0..3 {
            let g = &self.geo;
            let hole = g.spots.iter().find(|s| s.to - s.from >= 1.0).map(|s| rect(0, s.from.ceil() as i32, g.low_wide.floor() as i32 - 8, (s.to.floor() - s.from.ceil()).max(0.0) as i32));
            let screen = self.wl.inner.screens().first().cloned().unwrap_or_default();
            let mut spec = self.spec(if self.covered() { Layer::Bottom } else { Layer::Top }, 0.0, 0.0, g.wide, 0.0);
            spec.screen = screen.name;
            spec.keys = if !self.needs() { Keys::None } else if self.taking { Keys::Exclusive } else { Keys::OnDemand };
            spec.exclusive = if self.room_refused { g.narrow.round() as i32 } else { 0 };
            spec.input = hole.map(|h| around(spec.w, screen.h as i32, h));
            let tall = std::cell::Cell::new(self.pages.tall);
            self.face(BAR, Some(spec), |b, u, _| tall.set(b.draw_bar(u)));
            if self.page.is_empty() || tall.get() == self.pages.tall {
                break;
            }
            // How high the panel is, is only known once it has been drawn.
            self.pages.tall = tall.get();
            self.measure()
        }
    }
    pub fn crossings(&self) -> Vec<logic::Cross> {
        let mut all = self.dividers();
        let (s, g) = (self.screen(), &self.geo);
        if !self.covered() && !self.filled {
            if self.expanded {
                all.push(logic::Line { key: "bar".into(), vertical: true, at: s.x + g.wide, start: s.y, length: s.h, ..Default::default() })
            }
            if let Some(e) = self.stack_line() {
                all.push(logic::Line { key: "stack".into(), vertical: false, at: s.y + e + 2.0, start: s.x, length: g.low_wide, ..Default::default() })
            }
        }
        let frames = self.frames();
        logic::crossings(&all, 10.0).into_iter().filter(|c| !frames.iter().any(|w| w.within(c.x, c.y, 10.0, 30.0))).collect()
    }
    fn show_others(&mut self) {
        let s = self.screen();
        let g = (self.geo.wide, self.geo.scale);
        // The other half of the edge of the bar, over the first pixels of the page. It stays where it was taken until it is left.
        let held = self.over.held.as_ref().is_some_and(|h| h.name == ("sash", key("bar"))) && self.over.held_on == Some(RIM);
        if !held { self.over.rim = g.0 }
        let at = self.over.rim;
        let spec = (!self.covered() && (!self.filled || held)).then(|| self.spec(Layer::Top, at, 0.0, 7.0, 0.0));
        self.face(RIM, spec, |b, u, r| b.draw_edge(u, r, -2.5, at));
        // Dividers between pages.
        let lines = if self.held.is_empty() { self.dividers() } else { self.held_lines.clone() };
        for n in 0..4u8 {
            let l = lines.get(n as usize).cloned();
            let spec = l.as_ref().map(|l| if l.vertical { self.spec(Layer::Top, l.at - 6.0 - s.x, l.start - s.y, 12.0, l.length) } else { self.spec(Layer::Top, l.start - s.x, l.at - 6.0 - s.y, l.length, 12.0) });
            self.face(("divider", n), spec, |b, u, r| if let Some(l) = l { b.draw_divider(u, r, l) })
        }
        // The crossings, over the lines that meet there.
        let knots = self.cross_held.clone().unwrap_or_else(|| self.crossings());
        for n in 0..6u8 {
            let c = knots.get(n as usize).cloned();
            let spec = c.as_ref().map(|c| self.spec(Layer::Overlay, c.x - 11.0 - s.x, c.y - 11.0 - s.y, 22.0, 22.0));
            self.face(("divider", 20 + n), spec, |_, u, r| if let Some(c) = c { draw_knot(u, r, n, c) })
        }
        // The lines that are held and their fractions: seen, never touched.
        let edge = self.held_bar.map(|was| (s.x + was, s.x + self.geo.wide));
        let guides = if self.held.is_empty() { Vec::new() } else { logic::guides(&self.held, edge, &self.held_lines) };
        for n in 0..4u8 {
            let one = guides.get(n as usize).cloned();
            let spec = one.as_ref().map(|l| {
                let mut p = if l.vertical { self.spec(Layer::Top, l.at - 20.0 - s.x, l.start - s.y, 40.0, l.length) } else { self.spec(Layer::Top, l.start - s.x, l.at - 12.0 - s.y, l.length, 24.0) };
                p.input = Some(Vec::new());
                p
            });
            self.face(("guide", n), spec, |_, u, r| if let Some(l) = one {
                let (t, ink) = (u.px(2.0), grey(if l.label.is_empty() { 0xd4d4d8 } else { WHITE }));
                u.c.fill(if l.vertical { rect(r.x + (r.w - t) / 2, 0, t, r.h) } else { rect(0, r.y + (r.h - t) / 2, r.w, t) }, ink);
                if !l.label.is_empty() {
                    let (w, h) = (u.px(40.0), u.px(24.0));
                    let c = rect((r.w - w) / 2, (r.h - h) / 2, w, h);
                    u.c.fill(c, ink);
                    u.c.write_as(c, l.label, 13.0, Kind::Bold, grey(GROUND), Align::Middle);
                }
            })
        }
        // Frames of the floating pages.
        let frames: Vec<logic::Win> = self.frames().into_iter().take(3).cloned().collect();
        for n in 0..3u8 {
            let w = frames.get(n as usize).cloned();
            let spec = w.as_ref().map(|w| {
                let (b, rim, head) = (self.frame_box(w), super::place::RIM, super::place::HEAD);
                let mut p = self.spec(Layer::Top, b.x - rim - s.x, b.y - head - s.y, b.w + rim * 2.0, b.h + head + rim);
                // The first pixels of the page are kept too: Chrome shows its "exit full screen" button when they are touched.
                p.input = Some(around(p.w, p.h, rect(rim as i32, head as i32 + 4, b.w as i32, b.h as i32 - 4)));
                p
            });
            self.face(("float", n), spec, |b, u, r| if let Some(w) = w { b.draw_frame(u, r, w) })
        }
        // Where a row pulled out of the bar will float.
        let land = self.drag_out.map(|at| logic::float_box(self.beside(), Some(at), None));
        let spec = land.map(|b| {
            let mut p = self.spec(Layer::Top, b.x - s.x, b.y - s.y, b.w, b.h);
            p.input = Some(Vec::new());
            p
        });
        self.face(("landing", 0), spec, |_, u, r| {
            u.c.fill(r, faint(0x17171c, 0x55));
            let t = u.px(2.0);
            u.c.border(r, t, grey(WHITE))
        });
        // Chrome shows its "exit full screen" button when the pointer touches its first pixels.
        let view = self.focused().map(|f| f.view);
        let spec = (view.is_some() && self.windows.iter().any(|w| w.chrome() && Some(w.view) == view) && s.w - g.0 >= 1.0).then(|| self.spec(Layer::Top, g.0, 0.0, s.w - g.0, 4.0));
        self.face(("shield", 0), spec, |_, _, _| {});
        // Alt+Tab, in the middle of the screen.
        let spec = self.walk.as_ref().filter(|w| w.shown).map(|w| {
            // In whole pixels, as it is drawn: a row that is cut would not be there at all.
            let one = (super::view::WALK_ROW * g.1).round() + self.geo.gap.max(1) as f64;
            let rows = w.keys.iter().filter(|k| self.items.iter().any(|i| i.key == **k)).count().min(((s.h - 80.0) * g.1 / one) as usize).max(1);
            let (wide, high) = ((s.w - 40.0).min(520.0), ((rows as f64 * one + 2.0 * g.1.round()) / g.1).ceil());
            // Between two pixels, one of its edges would be lost.
            let whole = |from: f64| (0..20).map(|n| from.floor() + n as f64).find(|v| ((v * g.1).round() - v * g.1).abs() < 0.01).unwrap_or(from);
            self.spec(Layer::Overlay, whole((s.w - wide) / 2.0), whole((s.h - high) / 2.0), wide, whole(high))
        });
        self.face(("walk", 0), spec, |b, u, r| if let Some(w) = &b.walk { b.draw_walk(u, r, w) });
        // Choices beside the bar.
        let lines: Vec<(String, Do)> = self.menu.as_ref().map_or(Vec::new(), |m| m.lines.clone());
        let gap = self.geo.gap as f64 / g.1.max(0.1);
        let spec = self.menu.as_ref().filter(|m| !m.lines.is_empty()).map(|m| {
            let h = m.lines.len() as f64 * (30.0 + gap) - gap;
            self.spec(Layer::Overlay, g.0, m.y.min(s.h - h).max(0.0), 170.0, h.ceil())
        });
        self.face(("menu", 0), spec, |_, u, r| {
            u.c.fill(r, grey(GROUND));
            let h = u.px(30.0);
            for (n, (text, act)) in lines.into_iter().enumerate() {
                u.line(rect(0, n as i32 * (h + u.gap), r.w, h), ("menu", n as u64), Line { text: &text, ground: BLOCK, ..Line::default() }, click(move |b| {
                    b.menu = None;
                    act(b)
                }))
            }
        })
    }
    fn draw_divider(&self, u: &mut Ui, r: Rect, l: logic::Line) {
        let name = ("sash", key(&l.key));
        if self.lit_lines.contains(&l.key) || self.over.sash && u.over(name) && !u.held(name) {
            let t = u.px(2.0);
            u.c.fill(if l.vertical { rect(r.x + (r.w - t) / 2, 0, t, r.h) } else { rect(0, r.y + (r.h - t) / 2, r.w, t) }, grey(0xd4d4d8))
        }
        let scale = u.c.scale;
        let cursor = if !self.over.sash && !u.held(name) { Cursor::Default } else if l.vertical { Cursor::EwResize } else { Cursor::NsResize };
        u.hit_as(r, name, Act::Pull(Rc::new(move |b, p| match p {
            Pull::Down(x, y) => {
                b.over.start = (x, y);
                b.lines_take(&[l.key.clone()])
            }
            Pull::Move(x, y) => b.lines_to((x - b.over.start.0) / scale, (y - b.over.start.1) / scale),
            Pull::Up => b.lines_end(),
            // Equal halves.
            Pull::Twice => {
                b.held.clear();
                if l.key == "main" { b.resize_pane(&l, 0.5) }
                b.settled()
            }
        })), None, cursor)
    }
    /// Frame of a floating page: it is moved by it, resized by its corners, and a double click puts it back in the list. Its head has its
    /// title and what makes it go: put away (a click in the list brings it back), a page like the others, closed.
    fn draw_frame(&self, u: &mut Ui, r: Rect, w: logic::Win) {
        let (a, id) = (w.address.clone(), key(&w.address));
        let item = self.all.iter().find(|i| i.address == a && i.hover).cloned();
        let on = self.over.on.is_some_and(|o| o.0 == "float" && self.faces.get(&o).is_some_and(|h| h.iter().any(|h| h.name == ("frame", id))));
        let lit = self.grab.as_ref().is_some_and(|g| g.address == a) || on;
        let (rim, head) = (u.px(super::place::RIM), u.px(super::place::HEAD));
        let ground = grey(if lit { 0x3a3a42 } else { 0x1e1e24 });
        for part in [rect(0, 0, r.w, head), rect(0, r.h - rim, r.w, rim), rect(0, head, rim, r.h - head - rim), rect(r.w - rim, head, rim, r.h - head - rim)] {
            u.c.fill(part, ground)
        }
        let t = u.px(1.0).max(1);
        u.c.border(r, t, grey(if lit { 0x8b8b94 } else { 0x3a3a42 }));
        let grab = |mode: logic::Corner, a: String| -> Rc<dyn Fn(&mut Bar, Pull)> { Rc::new(move |b, p| match p {
            Pull::Down(..) => b.grab_start(Some(a.clone()), mode),
            Pull::Up => b.grab_end(),
            Pull::Twice => {
                b.grab_end();
                if let Some(i) = b.all.iter().find(|i| i.address == a && i.shown).cloned().filter(|_| matches!(mode, logic::Corner::Move)) { b.float_back(&i, false, None) }
            }
            Pull::Move(..) => {}
        }) };
        let whole = ("frame", id);
        u.hit_as(r, whole, Act::Pull(grab(logic::Corner::Move, a.clone())), None, if u.held(whole) { Cursor::Grabbing } else { Cursor::Grab });
        let (side, thick) = (u.px(20.0), u.px(3.0));
        use logic::Corner::*;
        for (n, mode) in [LeftTop, RightTop, LeftBottom, RightBottom].into_iter().enumerate() {
            let (east, south) = (n % 2 == 1, n > 1);
            let c = rect(if east { r.w - side } else { 0 }, if south { r.h - side } else { 0 }, side, side);
            let name = ("corner", id.wrapping_add(n as u64));
            if u.over(name) || u.held(name) {
                u.c.fill(rect(c.x, if south { c.bottom() - thick } else { c.y }, c.w, thick), grey(WHITE));
                u.c.fill(rect(if east { c.right() - thick } else { c.x }, c.y, thick, c.h), grey(WHITE))
            }
            u.hit_as(c, name, Act::Pull(grab(mode, a.clone())), None, if east == south { Cursor::NwseResize } else { Cursor::NeswResize })
        }
        let one = u.px(32.0);
        let mut x = r.w - u.px(14.0);
        let mut take = || { x -= one; rect(x, 0, one, head) };
        let (own, b) = (item.clone(), a.clone());
        u.glyph(take(), ("frame-close", id), "x", 18.0, IDLE, click(move |s| match &own { Some(i) => s.close(i), None => s.dispatch(vec![format!("hl.dsp.window.close({{{}}})", win(&b))]) }));
        if let Some(i) = item.clone().filter(|i| !i.born) {
            u.glyph(take(), ("frame-back", id), "square", 14.0, IDLE, click(move |s| s.float_back(&i, false, None)))
        }
        u.glyph(take(), ("frame-away", id), "minus", 18.0, IDLE, click(move |s| s.put_away(&a)));
        let m = u.px(12.0);
        u.c.write(rect(m, 0, x - m - u.px(6.0), head), item.as_ref().map_or(&w.title, |i| &i.title), 13.0, grey(if lit { WHITE } else { 0xa5a5ae }), Align::Left);
    }
}
/// Where lines meet, those of the bar too: all of them are pulled at once, each its own way.
fn draw_knot(u: &mut Ui, r: Rect, n: u8, c: logic::Cross) {
    let scale = u.c.scale;
    let (bar, stack) = (c.keys.iter().any(|k| k == "bar"), c.keys.iter().any(|k| k == "stack"));
    let end = |b: &mut Bar| {
        b.lines_end();
        b.edge_end();
        b.stack_end();
        (b.cross_held, b.held_bar) = (None, None)
    };
    u.hit_as(r, ("knot", n as u64), Act::Pull(Rc::new(move |b, p| match p {
        Pull::Down(x, y) => {
            b.over.start = (x, y);
            b.over.wide = b.geo.wide;
            b.cross_held = Some(b.crossings());
            b.lit_lines.clear();
            b.lines_take(&c.keys);
            if bar {
                b.held_bar = Some(b.geo.wide);
                b.edge_take()
            }
            if stack { b.stack_take() }
        }
        Pull::Move(x, y) => {
            let (x, y) = ((x - b.over.start.0) / scale, (y - b.over.start.1) / scale);
            if !b.held.is_empty() { b.lines_to(x, y) }
            if bar { b.edge_to(b.over.wide + x) }
            if stack { b.stack_to(-y) }
        }
        Pull::Up => end(b),
        Pull::Twice => end(b),
    })), None, Cursor::AllScroll)
}
