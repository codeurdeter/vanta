//! The panels, which open right under the first line of the bar, and what is typed in all its fields.
use super::bar::*;
use crate::screen::draw::*;
use super::find;
use super::logic;
use super::power::{Blue, Lock, Wifi};
use crate::screen::text::Kind;
use super::ui::*;
use super::view::{scroller, Deck, Menu, Parts};
use crate::screen::wl::{Cursor, Keysym, Mods};
use serde_json::{json, Value};
use std::cell::{Cell as Slot, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub id: String,
    pub text: String,
    pub image: String,
}
impl Clip {
    pub fn read(v: &Value) -> Clip {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Clip { id: s("id"), text: s("text"), image: s("image") }
    }
}
const ZOOMS: [&str; 4] = ["zoom0", "zoom1", "zoom2", "zoom3"];
#[derive(Default)]
pub struct Pages {
    pub fields: HashMap<&'static str, Edit>,
    pub active: Option<&'static str>,
    /// How high the panel is, all of it, and the conversation with Claude.
    pub tall: i32,
    pub talk_tall: i32,
    pub seen_talk: Slot<i32>,
    pub scroll: HashMap<&'static str, i32>,
    /// Parts whose height is known once they are drawn.
    inner: RefCell<HashMap<&'static str, i32>>,
    pub looking: bool,
    pub blue: Blue,
    pub blue_agent: crate::system::blue::Shared,
    pub wifi: Wifi,
    pub pairing: String,
    pub pairing_path: String,
    pub blue_step: &'static str,
    pub blue_seq: u64,
    pub blue_say: (String, String),
    pub blue_confirm: Option<(String, u32)>,
    pub blue_code_for: String,
    pub blue_digits: bool,
    pub problem: String,
    pub asking: String,
    pub joining: String,
    clip_at: usize,
    phones: Vec<Value>,
    phones_read: bool,
    facts: HashMap<String, String>,
    shown: bool,
    /// The zoom asked for, screen by screen, until it is there.
    zoom: HashMap<String, i64>,
    ticks: u32,
}
impl Pages {
    pub fn text(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", |e| &e.text)
    }
    pub fn set(&mut self, name: &'static str, text: &str) {
        self.fields.insert(name, Edit { text: text.into(), at: text.len(), from: text.len() });
    }
    pub fn focus_on(&mut self, name: &'static str, text: &str, all: bool) {
        self.set(name, text);
        if all {
            self.fields.get_mut(name).unwrap().from = 0
        }
        self.active = Some(name)
    }
    pub fn blur(&mut self) {
        self.active = None
    }
    /// The word under the caret.
    pub fn whole(&mut self, name: &str) {
        if let Some(e) = self.fields.get_mut(name) {
            (e.from, e.at) = (word(&e.text, e.at, false), word(&e.text, e.at, true))
        }
    }
    pub fn scrolled(&self, name: &str, more: i32) -> i32 {
        self.scroll.get(name).copied().unwrap_or(0).clamp(0, more.max(0))
    }
    pub fn open(&mut self, page: &'static str) {
        (self.tall, self.clip_at, self.ticks, self.shown) = (0, 0, 0, false);
        self.scroll.clear();
        self.inner.borrow_mut().clear();
        if page != "bluetooth" || self.pairing.is_empty() {
            self.problem.clear();
        }
        self.blue_agent.lock().unwrap().open = page == "bluetooth";
        self.asking.clear();
        self.zoom.clear();
        self.active = (page == "clipboard").then_some("clip");
        self.fields.retain(|k, _| *k == "address");
        self.set("clip", "")
    }
    /// The letters written instead of what was selected.
    fn write(&mut self, name: &'static str, text: &str, most: usize) -> bool {
        let e = self.fields.entry(name).or_default();
        let (a, b) = (e.at.min(e.from), e.at.max(e.from));
        let room = most.saturating_sub(e.text.chars().count() - e.text[a..b].chars().count());
        let own: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(room).collect();
        if own.is_empty() && a == b {
            return false;
        }
        e.text.replace_range(a..b, &own);
        (e.at, e.from) = (a + own.len(), a + own.len());
        true
    }
    /// What a key does to a text. None: not a key for it; true: the letters changed.
    fn press(&mut self, name: &'static str, sym: Keysym, mods: Mods) -> Option<bool> {
        let e = self.fields.entry(name).or_default();
        let (a, b, some) = (e.at.min(e.from), e.at.max(e.from), e.at != e.from);
        let go = |e: &Edit, far: bool, on: bool| match (far, on) {
            (true, on) => word(&e.text, e.at, on),
            (_, true) => e.text[e.at..].chars().next().map_or(e.at, |c| e.at + c.len_utf8()),
            _ => e.text[..e.at].chars().next_back().map_or(e.at, |c| e.at - c.len_utf8()),
        };
        let to = match sym {
            Keysym::Left | Keysym::KP_Left => if some && !mods.shift && !mods.ctrl { a } else { go(e, mods.ctrl, false) },
            Keysym::Right | Keysym::KP_Right => if some && !mods.shift && !mods.ctrl { b } else { go(e, mods.ctrl, true) },
            Keysym::Home | Keysym::KP_Home => 0,
            Keysym::End | Keysym::KP_End => e.text.len(),
            Keysym::BackSpace | Keysym::Delete | Keysym::KP_Delete => {
                let (a, b) = if some { (a, b) } else { let o = go(e, mods.ctrl, sym != Keysym::BackSpace); (o.min(e.at), o.max(e.at)) };
                e.text.replace_range(a..b, "");
                (e.at, e.from) = (a, a);
                return Some(a != b);
            }
            Keysym::a if mods.ctrl => {
                (e.from, e.at) = (0, e.text.len());
                return Some(false);
            }
            _ => return None,
        };
        e.at = to;
        if !mods.shift {
            e.from = to
        }
        Some(false)
    }
}
/// The end of the word, or its start.
fn word(t: &str, at: usize, on: bool) -> usize {
    let own = |c: char| c.is_alphanumeric();
    if on {
        let rest = &t[at..];
        let skip = rest.find(own).unwrap_or(rest.len());
        at + rest[skip..].find(|c| !own(c)).map_or(rest.len(), |n| skip + n)
    } else {
        let rest = &t[..at];
        let end = rest.rfind(own).map_or(0, |n| n + rest[n..].chars().next().unwrap().len_utf8());
        rest[..end].rfind(|c| !own(c)).map_or(0, |n| n + rest[n..].chars().next().unwrap().len_utf8())
    }
}

/// Blocks under each other, with the same line between all of them.
struct Down {
    r: Rect,
    y: i32,
    gap: i32,
}
impl Down {
    fn new(r: Rect, gap: i32) -> Down {
        Down { y: r.y, r, gap }
    }
    fn next(&mut self, h: i32) -> Rect {
        let r = rect(self.r.x, self.y, self.r.w, h);
        self.y += h + self.gap;
        r
    }
    fn tall(&self) -> i32 {
        (self.y - self.gap - self.r.y).max(0)
    }
}
type Own = (&'static str, &'static str, bool, Click);

impl Bar {
    // ---- Typing -----------------------------------------------------------------------------
    /// A field was clicked.
    pub fn field_taken(&mut self, name: &'static str) {
        match name {
            "address" => return self.edit(false),
            "name" => {}
            _ if name.starts_with("zoom") => {
                let n = ZOOMS.iter().position(|z| *z == name).unwrap_or(0);
                let v = self.screens.get(n).map_or(100, |s| self.pages.zoom.get(&s.0).copied().unwrap_or(s.1));
                self.pages.focus_on(name, &v.to_string(), true)
            }
            _ => {
                let end = self.pages.text(name).len();
                let e = self.pages.fields.entry(name).or_default();
                (e.at, e.from) = (end, end)
            }
        }
        self.pages.active = Some(name);
        self.editing = true
    }
    /// The field of a panel is left; the panel stays, and keeps the keyboard.
    pub fn typing_end(&mut self) {
        if self.page.is_empty() {
            return self.end_edit();
        }
        if let Some(n) = self.pages.active.take() {
            if n.starts_with("zoom") || n.starts_with("num") || n == "password" || n == "blue_code" {
                self.pages.fields.remove(n);
            }
        }
        self.editing = false
    }
    pub fn typed(&mut self, sym: Keysym, text: &str, mods: Mods) {
        let Some(name) = self.pages.active else {
            if sym == Keysym::Escape {
                self.leave_page()
            }
            return;
        };
        let enter = matches!(sym, Keysym::Return | Keysym::KP_Enter);
        match sym {
            Keysym::Escape => return match name {
                "address" | "name" => self.end_edit(),
                "clip" | "date" => self.leave_page(),
                "password" => {
                    self.pages.asking.clear();
                    self.typing_end()
                }
                "blue_code" => {
                    self.blue_code_cancel();
                    self.typing_end()
                }
                _ => self.typing_end(),
            },
            _ if enter => return self.accept(name),
            Keysym::Right | Keysym::End if name == "address" && !mods.shift && !mods.ctrl => {
                let e = &self.pages.fields["address"];
                let own = self.choices.get(self.choice.max(0) as usize).map(|c| c.rest.clone()).filter(|r| self.choice >= 0 && self.choosing() && !self.query.is_empty() && !r.is_empty() && e.at == e.text.len() && e.from == e.at);
                if let Some(rest) = own {
                    let text = format!("{}{rest}", e.text.trim());
                    self.pages.set("address", &text);
                    return self.letters(name);
                }
            }
            Keysym::Down | Keysym::Up | Keysym::Tab | Keysym::ISO_Left_Tab => {
                let by = if matches!(sym, Keysym::Down | Keysym::Tab) && !(sym == Keysym::Tab && mods.shift) { 1 } else { -1 };
                if name == "address" && self.choosing() {
                    self.choice = (self.choice + by).min(self.choices.len() as i64 - 1).max(0);
                    self.pages_in_sight("results", self.choice as i32, 30.0, self.choices.len() as i32, self.geo.list.h)
                } else if name == "clip" {
                    let last = self.clip_rows().len() as i64 - 1;
                    self.pages.clip_at = (self.pages.clip_at as i64 + by).min(last).max(0) as usize;
                    self.clip_in_sight()
                }
                return;
            }
            _ => {}
        }
        if mods.ctrl && !mods.alt {
            let e = self.pages.fields.get(name).cloned().unwrap_or_default();
            let own = e.text[e.at.min(e.from)..e.at.max(e.from)].to_string();
            match sym {
                Keysym::c | Keysym::x if name != "password" => {
                    if !own.is_empty() {
                        self.run(&["wl-copy", "--", &own]);
                        if sym == Keysym::x && self.pages.write(name, "", usize::MAX) {
                            self.letters(name)
                        }
                    }
                    return;
                }
                Keysym::v => {
                    return self.mail.job(|| super::jobs::said(&["wl-paste", "--no-newline", "--type", "text"]), move |b: &mut Bar, t| if b.pages.active == Some(name) { b.write_in(name, t.trim_end_matches('\n')) });
                }
                _ => {}
            }
        }
        match self.pages.press(name, sym, mods) {
            Some(true) => self.letters(name),
            Some(false) => {}
            None if !text.is_empty() => self.write_in(name, text),
            None => {}
        }
    }
    fn write_in(&mut self, name: &'static str, text: &str) {
        let number = name.starts_with("zoom") || name.starts_with("num") || (name == "blue_code" && self.pages.blue_digits);
        if number && !text.bytes().all(|b| b.is_ascii_digit()) {
            return;
        }
        let most = if name == "blue_code" { 16 } else if number { 5 } else if name == "date" { 80 } else { 8000 };
        if self.pages.write(name, text, most) {
            self.letters(name)
        }
    }
    /// The letters of a field changed.
    fn letters(&mut self, name: &'static str) {
        match name {
            "address" => self.query = self.pages.text(name).trim().to_string(),
            "clip" => {
                self.pages.clip_at = 0;
                self.pages.scroll.remove("clips");
            }
            "date" => self.clock.restart(T::DateRest, 250),
            _ => {}
        }
    }
    fn accept(&mut self, name: &'static str) {
        let text = self.pages.text(name).trim().to_string();
        match name {
            "address" => self.submit(),
            "name" => {
                let n = self.naming.take();
                self.end_edit();
                if let Some(n) = n.filter(|_| !text.is_empty()) {
                    (n.done)(self, text)
                }
            }
            "clip" => if let Some(id) = self.clip_rows().get(self.pages.clip_at).map(|c| c.id.clone()) { self.clip_paste(&id) },
            "date" => {
                self.clock.stop(T::DateRest);
                self.set_clock(&text);
                self.leave_page()
            }
            "password" => {
                // (as it was typed, spaces included)
                let own = self.pages.text(name).to_string();
                if own.len() < 8 {
                    return self.pages.problem = "At least 8 characters".into();
                }
                self.typing_end();
                self.wifi_join(own)
            }
            "blue_code" => {
                if text.is_empty() {
                    return;
                }
                self.typing_end();
                self.blue_code_submit(text)
            }
            _ => {
                self.typing_end();
                let Ok(v) = text.parse::<i64>() else { return };
                match name {
                    "num-night" => self.night_to(v as f64),
                    "num-keys" => if let Some((_, max)) = self.key_light { self.set_key_light((v.clamp(0, 100) as f64 / 100.0 * max as f64).round() as i64) },
                    "num-mic" => if let Some(m) = self.sounds.source().map(|m| m.id) { self.sounds.set(m, false, Some(v.clamp(1, 100) as f64 / 100.0), Some(false)) },
                    _ => if let Some(s) = ZOOMS.iter().position(|z| *z == name).and_then(|n| self.screens.get(n)).map(|s| s.0.clone()) { self.zoom_set(&s, v.clamp(50, 250)) },
                }
            }
        }
    }
    pub fn set_clock(&mut self, format: &str) {
        let f = format.trim();
        if !f.is_empty() && f != self.format {
            self.format = f.into();
            self.setting(json!({"op": "set_clock", "format": f, "names": []}))
        }
    }
    fn night_to(&mut self, v: f64) {
        self.night(if v > 6400.0 { 6500 } else { ((v / 50.0).round() * 50.0).max(2000.0) as i64 })
    }
    /// A line of a list that has just been chosen with the keyboard.
    fn pages_in_sight(&mut self, name: &'static str, n: i32, tall: f64, count: i32, room: i32) {
        let one = (tall * self.geo.scale).round() as i32 + self.geo.gap;
        let more = (count * one - self.geo.gap - room).max(0);
        let at = self.pages.scrolled(name, more);
        self.pages.scroll.insert(name, at.min(n * one).max((n + 1) * one - self.geo.gap - room).clamp(0, more));
    }

    // ---- What a panel reads ------------------------------------------------------------------
    pub fn page_opened(&mut self) {
        match self.page {
            "settings" => {
                self.zoom_list();
                self.ask_status();
                self.clock.restart(T::Status, 3000);
                let _ = self.lamps.send(crate::system::machine::Lit::TellKeys);
            }
            "keys" => self.hypr.ask("j/binds", |b, text| if let Ok(v) = serde_json::from_str(text) { b.shortcuts = find::shortcuts(&v) }),
            "clock" => {
                let f = self.format.clone();
                self.pages.set("date", &f)
            }
            _ => self.panel_read(),
        }
        self.clock.restart(T::PanelTick, 2000)
    }
    fn panel_read(&mut self) {
        match self.page {
            "wifi" => self.wifi_read(self.pages.ticks % 5 == 0),
            "bluetooth" => self.blue_read(),
            "phone" => self.mail.job(|| crate::system::phone::run("list", "", ""), |b: &mut Bar, t| {
                b.pages.phones = serde_json::from_str::<Vec<Value>>(&t).unwrap_or_default();
                b.pages.phones_read = true
            }),
            "battery" => {
                let dir = self.battery_folder();
                self.mail.job(move || crate::system::battery::run(std::path::Path::new(&dir), "", "").unwrap_or_default(), |b: &mut Bar, t| b.pages.facts = t.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.trim().into())).collect())
            }
            _ => {}
        }
    }
    pub fn panel_tick(&mut self) {
        if ["wifi", "bluetooth", "phone", "battery"].contains(&self.page) {
            self.pages.ticks += 1;
            self.panel_read();
            self.clock.restart(T::PanelTick, 2000)
        }
    }
    fn battery_folder(&self) -> String {
        format!("/sys/class/power_supply/{}/", if self.battery.folder.is_empty() { "BAT0" } else { &self.battery.folder })
    }
    fn battery_stop(&mut self, end: i64) {
        let (dir, start) = (self.battery_folder(), if end >= 100 { 95 } else { (end - 30).max(50) });
        self.mail.job(move || crate::system::battery::run(std::path::Path::new(&dir), &start.to_string(), &end.to_string()), |b: &mut Bar, r| {
            if let Err(e) = r { eprintln!("battery: {e}") }
            b.panel_read()
        })
    }
    fn phone_tell(&mut self, what: &'static str, id: &str, more: &str) {
        self.pages.problem.clear();
        let (id, more) = (id.to_string(), more.to_string());
        self.mail.job(move || crate::system::phone::run(what, &id, &more), |b: &mut Bar, t| {
            b.pages.problem = t.trim().into();
            if b.page == "phone" { b.panel_read() }
        })
    }
    pub fn zoom_list(&mut self) {
        self.mail.job(|| super::jobs::said(&["vanta-zoom", "list"]), |b: &mut Bar, t| if let Ok(Value::Array(v)) = serde_json::from_str(&t) {
            b.screens = v.iter().map(|s| (s["name"].as_str().unwrap_or("").to_string(), s["percent"].as_i64().unwrap_or(100))).collect();
            b.pages.zoom.clear()
        })
    }
    fn zoom_set(&mut self, name: &str, percent: i64) {
        self.pages.zoom.insert(name.into(), percent);
        let (name, percent) = (name.to_string(), percent.to_string());
        self.mail.job(move || super::jobs::said(&["vanta-zoom", "set", &percent, &name]), |b: &mut Bar, _| b.zoom_list())
    }
    pub fn zoom_apply(&mut self) {
        for (name, v) in self.pages.zoom.clone() {
            if self.screens.iter().any(|s| s.0 == name && s.1 != v) {
                self.zoom_set(&name, v)
            }
        }
    }
    fn zoom_step(&mut self, name: &str, now: i64, by: i64) {
        self.pages.zoom.insert(name.into(), ((now as f64 / 5.0).round() as i64 * 5 + by).clamp(50, 250));
        self.clock.restart(T::ZoomRest, 450)
    }

    // ---- How they look -------------------------------------------------------------------------
    /// Says how high all of it is.
    pub fn draw_panel(&self, u: &mut Ui, s: Rect) -> i32 {
        let more = (self.pages.tall - s.h).max(0);
        let at = self.pages.scrolled("sheet", more);
        if more > 0 {
            u.hit_as(s, ("sheet", 0), Act::None, Some(scroller("sheet", more)), Cursor::Default)
        }
        let mut d = Down::new(rect(s.x, s.y - at, s.w, s.h), u.gap);
        match self.page {
            "settings" => self.draw_settings(u, &mut d),
            "sound" => self.draw_sound(u, &mut d),
            "phone" => self.draw_phone(u, &mut d),
            "battery" => self.draw_battery(u, &mut d),
            "clipboard" => self.draw_clips(u, &mut d),
            "notes" => self.draw_notes(u, &mut d),
            "clock" => self.draw_dates(u, &mut d),
            "wifi" => self.draw_wifi(u, &mut d),
            "bluetooth" => self.draw_blue(u, &mut d),
            "keys" => self.draw_keys(u, &mut d),
            _ => {}
        }
        d.tall()
    }
    /// Top line of a panel: its name, its own tools, and a cross that is always in the same corner.
    fn head(&self, u: &mut Ui, d: &mut Down, text: &str, value: &str, own: Vec<Own>) {
        let (one, sub) = (u.px(32.0), !self.came_from.is_empty());
        let mut all = vec![Cell::Share(1.0)];
        all.extend(own.iter().map(|_| Cell::Own(one)));
        all.push(Cell::Own(u.px(36.0)));
        let c = cells(d.next(one), u.gap, &all);
        u.line(c[0], ("head", 0), Line { text, value, sign: if sub { "chevron-left" } else { "" }, ground: BLOCK, idle: WHITE, ..Line::default() }, click(move |b| if sub { b.show("settings") } else { b.leave_page() }));
        for (n, ((sign, _, on, act), r)) in own.into_iter().zip(&c[1..]).enumerate() {
            u.tool(*r, ("head-tool", n as u64), Tool { sign, on, ..Tool::default() }, act)
        }
        u.tool(*c.last().unwrap(), ("head-close", 0), Tool { sign: "x", ..Tool::default() }, click(|b| b.leave_page()))
    }
    fn group(&self, u: &mut Ui, d: &mut Down, text: &str) {
        let r = d.next(u.px(24.0));
        u.caption(r, text)
    }
    /// A list that slides inside its panel: no higher than its place. `all`: how high it would be. Says where its first line goes, and
    /// the place itself, to be given back.
    fn slide(&self, u: &mut Ui, r: Rect, name: &'static str, all: i32) -> i32 {
        let more = (all - r.h).max(0);
        u.hit_as(r, (name, 0), Act::None, Some(scroller(name, more)), Cursor::Default);
        r.y - self.pages.scrolled(name, more)
    }
    /// What is left for such a list, under what is already there and above `under`.
    fn left(&self, d: &Down, under: i32) -> i32 {
        (self.geo.sheet_most - (d.y - d.r.y) - under).max(0)
    }
    fn words(&self, u: &mut Ui, d: &mut Down, text: &str, ink: u32, size: f64, above: f64, under: f64) {
        let (m, a) = (u.px(8.0), u.px(above));
        let h = u.c.paragraph(rect(d.r.x + m, d.y + a, d.r.w - 2 * m, 1), text, size, Kind::Plain, grey(ink), 60);
        d.next(h + u.px(above + under));
    }
    /// A level on one line: its sign is a switch, then its name, a thin line that is the value itself, and the number, for exact values:
    /// drag it or scroll on it for the smallest change, click it to type.
    #[allow(clippy::too_many_arguments)]
    fn level(&self, u: &mut Ui, r: Rect, field: &'static str, sign: &str, name: &str, unit: &str, t: Track, fine: f64, tap: Do, set: Set) {
        let id = key(field);
        let (strip, number): (Name, Name) = (("level", id), ("level", id + 1));
        u.c.fill(r, grey(ROW));
        let one = u.px(32.0);
        u.tool(rect(r.x, r.y, one, r.h), ("level", id + 2), Tool { sign, size: 16.0, ground: ROW, idle: if t.off { QUIET } else { IDLE }, ..Tool::default() }, Rc::new(move |b, n| if n == 1 { tap(b) }));
        let named = if !name.is_empty() && r.w >= u.px(300.0) { u.px(100.0) } else { 0 };
        u.c.write(rect(r.x + one, r.y, named, r.h), name, 12.0, grey(IDLE), Align::Left);
        let own = u.px(if unit == " %" { 52.0 } else { 62.0 });
        let value = if u.held(number) { u.shown(number, t.value) } else { u.shown(strip, t.value) };
        let line = rect(r.x + one + named, r.y, r.w - one - named - own, r.h);
        let (_, _) = u.track(line, strip, Track { ground: 0x313137, value, ..t }, set.clone());
        let n = rect(r.right() - own, r.y, own, r.h);
        let typed = self.pages.active == Some(field);
        if typed {
            u.field(n, field, Field { ground: 0x2b2b33, size: 12.0, left: 8.0, align: Align::Middle, ..Field::default() });
            return;
        }
        let (over, m) = (u.over(number), u.px(8.0));
        u.c.fill(n, grey(if over { 0x2b2b33 } else { ROW }));
        u.c.write_as(rect(n.x, n.y, n.w - m, n.h), &format!("{value:.0}{unit}"), 12.0, Kind::Digits, grey(if t.off { QUIET } else { 0xededf0 }), Align::Right);
        let (step, wheel) = (u.c.scale * 5.0, set.clone());
        let pull = move |b: &mut Bar, p: Pull| match p {
            Pull::Down(x, _) => b.over.start = (x, 0.0),
            Pull::Move(x, _) => {
                let by = ((x - b.over.start.0) / step).trunc();
                if by != 0.0 || b.over.value.is_some() {
                    let v = (value + by * fine).clamp(t.from, t.to);
                    b.over.value = Some(v);
                    set(b, v, false)
                }
            }
            Pull::Up => match b.over.value.take() {
                Some(v) => set(b, v, true),
                None => {
                    b.pages.focus_on(field, &format!("{value:.0}"), true);
                    b.editing = true
                }
            },
            Pull::Twice => {}
        };
        u.hit_as(n, number, Act::Pull(Rc::new(pull)), Some(Rc::new(move |b, up, _| {
            let v = (value + if up { fine } else { -fine }).clamp(t.from, t.to);
            wheel(b, v, false);
            wheel(b, v, true)
        })), Cursor::EwResize)
    }
    fn tiles(&self, u: &mut Ui, d: &mut Down, group: &str) {
        let all: Vec<_> = self.actions().into_iter().filter(|a| a.group == group).collect();
        if all.is_empty() {
            return;
        }
        let per = if all.len() > 5 && d.r.w < u.px(312.0) { (all.len() + 1) / 2 } else { all.len() };
        for row in all.chunks(per) {
            let r = d.next(u.px(54.0));
            for (a, r) in row.iter().zip(cells(r, u.gap, &vec![Cell::Share(1.0); row.len()])) {
                let asked = a.power && self.pending_power == a.id;
                let own = a.clone();
                u.tile(r, ("tile", key(&a.id)), a.glyph, if asked { "Sure?" } else { a.tile }, a.on || asked, false, click(move |b| b.act(&own)))
            }
        }
    }
    fn modes(&self, u: &mut Ui, d: &mut Down) {
        let all: Vec<(&str, &'static str)> = [("power-saver", "Quiet"), ("balanced", "Balanced"), ("performance", "Fast")].into_iter().filter(|m| self.battery.modes.iter().any(|o| o == m.0)).collect();
        if all.is_empty() {
            return;
        }
        let r = d.next(u.px(28.0));
        for ((mode, text), r) in all.iter().zip(cells(r, u.gap, &vec![Cell::Share(1.0); all.len()])) {
            let own = mode.to_string();
            u.line(r, ("mode", key(mode)), Line { text, middle: true, on: self.battery.mode == *mode, ..Line::default() }, click(move |b| b.set_mode(&own)))
        }
    }

    fn draw_settings(&self, u: &mut Ui, d: &mut Down) {
        self.head(u, d, "Settings", "", vec![
            ("keyboard", "", false, click(|b| b.show("keys"))),
            ("chevrons-left", "", false, click(|b| {
                b.leave_page();
                b.toggle()
            })),
        ]);
        let one = u.px(28.0);
        let start = |u: &mut Ui, d: &mut Down, id: u64, sign: &str, text: &str, act: Click| u.line(d.next(one), ("start", id), Line { sign, text, value: "start", ..Line::default() }, act);
        // Only there when something is stopped and needs a hand.
        if !self.online {
            start(u, d, 0, "globe", "Chrome", click(|b| b.start_chrome("")))
        }
        if self.personal && !self.terminal_ready {
            start(u, d, 1, "terminal", "Terminal", click(|b| b.poll_terminal(true)))
        }
        if self.personal && self.status.2 == Some(false) {
            start(u, d, 2, "cloud", "Google Drive", click(|b| b.run(&["systemctl", "--user", "restart", "rclone-drive.service"])))
        }
        for w in &self.workspaces {
            let c = cells(d.next(one.max(u.px(36.0))), u.gap, &[Cell::Share(1.0), Cell::Own(u.px(36.0))]);
            let (a, b) = (w.clone(), w.clone());
            u.line(c[0], ("work", key(w)), Line { sign: "folder-open", text: w, ..Line::default() }, click(move |s| s.send(json!({"op": "restore_workspace", "name": a}))));
            u.tool(c[1], ("work-x", key(w)), Tool { sign: "x", ..Tool::default() }, click(move |s| s.setting(json!({"op": "delete_workspace", "name": b}))))
        }
        if self.personal {
            self.tiles(u, d, "link");
            self.tiles(u, d, "take")
        }
        let high = u.px(34.0);
        if let Some(s) = self.sounds.sink() {
            let value = if s.short.is_empty() { &s.label } else { &s.short };
            u.line(d.next((34.0 * u.c.scale).floor() as i32), ("to-sound", 0), Line { sign: "volume-2", text: "Sound", value, ..Line::default() }, click(|b| b.show("sound")))
        }
        let night = Track { from: 2000.0, to: 6500.0, step: 100.0, notch: 100.0, value: self.kelvin as f64, ..Track::default() };
        self.level(u, d.next(high), "num-night", "moon", "Night light", " K", night, 50.0, Rc::new(|b| b.night_toggle()), Rc::new(|b, v, end| if end { b.night_to(v) }));
        // Two or three levels are choices, more of them a line.
        if let Some((value, max)) = self.key_light {
            let r = d.next(high);
            if max <= 4 {
                let named = r.w >= u.px(300.0);
                let mut all = vec![Cell::Own(u.px(if named { 132.0 } else { 32.0 }))];
                all.resize(max as usize + 2, Cell::Share(1.0));
                let c = cells(r, 0, &all);
                u.label(c[0], "keyboard", "Keyboard light", named);
                for n in 0..=max {
                    let own = n.to_string();
                    let text = if n == 0 { "Off" } else if max == 1 { "On" } else if n == max { "Full" } else if max == 2 { "Low" } else { &own };
                    u.line(c[n as usize + 1], ("keys-light", n as u64), Line { text, middle: true, on: value == n, ..Line::default() }, click(move |b| b.set_key_light(n)))
                }
            } else {
                let t = Track { step: 5.0, value: value as f64 / max as f64 * 100.0, ..Track::default() };
                self.level(u, r, "num-keys", "keyboard", "Keyboard light", " %", t, 1.0, Rc::new(move |b| b.set_key_light(if value > 0 { 0 } else { max })), Rc::new(move |b, v, end| if end { b.set_key_light((v / 100.0 * max as f64).round() as i64) }))
            }
        }
        for (n, (name, percent)) in self.screens.iter().take(ZOOMS.len()).enumerate() {
            self.draw_zoom(u, d.next(u.px(40.0)), n, name, *percent)
        }
        // With a battery they are on its panel.
        if self.personal && !self.battery.there && !self.battery.modes.is_empty() {
            self.group(u, d, "Power");
            self.modes(u, d)
        }
        if self.personal {
            self.tiles(u, d, "power")
        }
    }
    /// Zoom of a screen, from 50 to 250 % in steps of 5. Applied on release: the bar itself is zoomed too, so a live change would move it
    /// away from the pointer.
    fn draw_zoom(&self, u: &mut Ui, r: Rect, n: usize, name: &str, now: i64) {
        let wanted = self.pages.zoom.get(name).copied().unwrap_or(now);
        let named = r.w >= u.px(300.0);
        let c = cells(r, 0, &[Cell::Own(u.px(if named { 132.0 } else { 32.0 })), Cell::Own(u.px(26.0)), Cell::Share(1.0), Cell::Own(u.px(26.0)), Cell::Own(u.px(58.0))]);
        u.label(c[0], "monitor", if self.screens.len() > 1 { name } else { "Screen zoom" }, named);
        for (k, sign, by) in [(1, "minus", -5), (3, "plus", 5)] {
            let own = name.to_string();
            u.tool(c[k], ("zoom-step", (n * 4 + k) as u64), Tool { sign, size: 15.0, ground: ROW, ..Tool::default() }, click(move |b| b.zoom_step(&own, wanted, by)))
        }
        let (s, id) = (c[2], ("zoom", n as u64));
        u.c.fill(s, grey(ROW));
        let at = |percent: i64| ((percent - 50) as f64 / 200.0 * s.w as f64).round() as i32;
        let awake = u.over(id) || u.held(id);
        let (h, y) = (u.px(if awake { 6.0 } else { 3.0 }), u.px(14.0));
        let line = rect(s.x, s.y + y - h / 2, s.w, h);
        u.c.fill(line, grey(0x313137));
        u.c.fill(rect(line.x, line.y, at(wanted), h), grey(if awake { WHITE } else { 0xa5a5ae }));
        for m in [75, 100, 125, 150, 175, 200, 225] {
            let (y, h) = (u.px(19.0), u.px(if m % 50 != 0 { 3.0 } else { 6.0 }));
            u.c.fill(rect(s.x + at(m), s.y + y, u.gap, h), grey(if m == 100 { WHITE } else { 0x55555e }))
        }
        let (w, y, h) = (u.px(3.0), u.px(7.0), u.px(14.0));
        u.c.fill(rect(s.x + (at(wanted) - w / 2).clamp(0, s.w - w), s.y + y, w, h), grey(WHITE));
        let (own, wheel) = (name.to_string(), name.to_string());
        let pull = move |b: &mut Bar, p: Pull| match p {
            Pull::Down(x, _) | Pull::Move(x, _) => {
                b.clock.stop(T::ZoomRest);
                let v = ((50.0 + (x - s.x as f64) / s.w as f64 * 200.0) / 5.0).round() as i64 * 5;
                b.pages.zoom.insert(own.clone(), v.clamp(50, 250));
            }
            Pull::Up => b.zoom_apply(),
            Pull::Twice => {}
        };
        let bar = rect(s.x, s.y, s.w, u.px(28.0));
        u.hit_as(bar, id, Act::Pull(Rc::new(pull)), Some(Rc::new(move |b, up, _| b.zoom_step(&wheel, wanted, if up { 5 } else { -5 }))), Cursor::Default);
        for m in [50, 100, 150, 200, 250] {
            if s.w <= u.px(150.0) && m != 100 {
                continue;
            }
            let text = m.to_string();
            let (w, y, h) = (u.c.width(&text, 9.0, Kind::Plain), u.px(25.0), u.px(13.0));
            let t = rect(s.x + (at(m) - w / 2).clamp(1, (s.w - w - 1).max(1)), s.y + y, w + 1, h);
            u.c.write(t, &text, 9.0, grey(if m == 100 { IDLE } else { QUIET }), Align::Left);
            let own = name.to_string();
            u.hit(rect(t.x - 3, t.y, t.w + 6, s.bottom() - t.y), ("zoom-to", (n * 1000) as u64 + m as u64), Act::Click(click(move |b| b.zoom_set(&own, m))))
        }
        // The value can also be typed.
        u.field(c[4], ZOOMS[n], Field { hint: &format!("{wanted} %"), hint_color: WHITE, ground: ROW, size: 12.0, left: 4.0, align: Align::Right, ..Field::default() });
    }
    /// Sound: where it goes, and the microphone. What plays has its controls under its own row; here only what has no row.
    fn draw_sound(&self, u: &mut Ui, d: &mut Down) {
        let off = self.sounds.muted();
        let own: Vec<Own> = if self.sounds.sink().is_some() { vec![(if off { "volume-x" } else { "volume-2" }, "", off, click(|b| b.sounds.mute_main()))] } else { Vec::new() };
        self.head(u, d, "Sound", "", own);
        let flat = d.r.w >= u.px(439.5);
        for h in &self.heard_rest {
            self.group(u, d, &h.name);
            let time = h.player.as_ref().is_some_and(|p| p.length > 0.0);
            let parts = Parts { buttons: h.player.is_some(), strip: !h.nodes.is_empty() || h.player.as_ref().is_some_and(|p| p.volume.is_some() && p.control), time };
            let r = d.next(self.geo.row * if time && !flat { 2 } else { 1 });
            u.c.fill(r, grey(BLOCK));
            self.draw_deck(u, r, Deck { id: key(&h.key), item: None, player: h.player.as_ref(), nodes: &h.nodes, ink: 0xb4b4bc, parts, flat })
        }
        let one = u.px(28.0);
        let goes = self.sounds.sink().map(|s| s.id);
        if !self.sounds.sinks().is_empty() {
            self.group(u, d, "Goes to")
        }
        for s in self.sounds.sinks() {
            let n = s.name.to_lowercase();
            let sign = if ["bluez", "headphone", "headset"].iter().any(|w| n.contains(w)) { "headphones" } else if n.contains("hdmi") || n.contains("displayport") { "picture-in-picture-2" } else { "volume-2" };
            let own = s.name.clone();
            u.line(d.next(one), ("sink", s.id as u64), Line { sign, text: &s.label, on: goes == Some(s.id), ..Line::default() }, click(move |b| b.sounds.choose(&own, true)))
        }
        let Some(mic) = self.sounds.source() else { return };
        self.group(u, d, "Microphone");
        let (id, muted) = (mic.id, mic.muted);
        let t = Track { from: 1.0, step: 5.0, value: mic.volume * 100.0, off: muted, ..Track::default() };
        self.level(u, d.next(u.px(34.0)), "num-mic", if muted { "mic-off" } else { "mic" }, "", " %", t, 1.0, Rc::new(move |b| b.sounds.set(id, false, None, Some(!muted))), Rc::new(move |b, v, end| if !end { b.sounds.set(id, false, Some(v / 100.0), muted.then_some(false)) }));
        for s in self.sounds.sources().iter().filter(|_| self.sounds.sources().len() > 1) {
            let own = s.name.clone();
            u.line(d.next(one), ("source", s.id as u64), Line { sign: "mic", text: &s.label, on: s.id == id, ..Line::default() }, click(move |b| b.sounds.choose(&own, false)))
        }
    }
    /// The phone: its battery, ring it, send it the page on screen or files. Its notifications come with the others.
    fn draw_phone(&self, u: &mut Ui, d: &mut Down) {
        self.head(u, d, "Phone", "", Vec::new());
        let page = self.active_tab().map(|t| t.url.clone()).filter(|t| find::web(t).is_some());
        for p in &self.pages.phones {
            let (s, yes) = (|k: &str| p[k].as_str().unwrap_or("").to_string(), |k: &str| p[k] == true);
            let (id, name, paired) = (s("id"), s("name"), yes("paired"));
            let ready = paired && yes("near");
            let charge = p["charge"].as_i64().unwrap_or(-1);
            let value = if ready { if charge >= 0 { format!("{charge} %{}", if yes("charging") { " +" } else { "" }) } else { String::new() } } else { (if paired { "away" } else if yes("asks") { "accept" } else if yes("asked") { "waiting…" } else { "pair" }).into() };
            let r = d.next(u.px(32.0));
            let (own, asks, asked, y) = (id.clone(), yes("asks"), yes("asked"), r.y as f64 / u.c.scale);
            u.line(r, ("phone", key(&id)), Line { sign: match p["type"].as_str() { Some("tablet") => "tablet", Some("phone") => "smartphone", _ => "laptop" }, text: &name, value: &value, on: ready, ..Line::default() }, Rc::new(move |b, button| {
                let id = own.clone();
                match button {
                    3 if paired => b.menu = Some(Menu { y, lines: vec![("Forget this phone".into(), Rc::new(move |b: &mut Bar| b.phone_tell("unpair", &id, "")) as Do)] }),
                    1 if !paired && !asked => b.phone_tell(if asks { "accept" } else { "pair" }, &id, ""),
                    _ => {}
                }
            }));
            let code = s("code");
            if !code.is_empty() {
                self.words(u, d, &format!("Same code on the phone? {code}"), IDLE, 12.0, 2.0, 4.0)
            }
            if ready {
                let r = d.next(u.px(54.0));
                let all = [("bell", "Ring", "ring"), ("globe", "Send page", "page"), ("file", "Send files", "file")];
                for ((sign, text, what), r) in all.into_iter().zip(cells(r, u.gap, &[Cell::Share(1.0); 3])) {
                    let (id, url) = (id.clone(), page.clone().filter(|_| what == "page").unwrap_or_default());
                    u.tile(r, ("phone-do", key(&id) ^ key(what)), sign, text, false, what == "page" && page.is_none(), click(move |b| b.phone_tell(what, &id, &url)))
                }
            }
        }
        if !self.pages.problem.is_empty() {
            self.words(u, d, &self.pages.problem, IDLE, 12.0, 4.0, 0.0)
        }
        if self.pages.phones_read && !self.pages.phones.iter().any(|p| p["paired"] == true) {
            self.words(u, d, "Install the KDE Connect app on the phone and open it on the same Wi-Fi: it appears here.", DIM, 12.0, 4.0, 8.0)
        }
    }
    /// Battery: state, power mode, charge limit and what the battery says about itself.
    fn draw_battery(&self, u: &mut Ui, d: &mut Down) {
        let (b, facts) = (&self.battery, &self.pages.facts);
        let fact = |k: &str| facts.get(k).map_or("", String::as_str);
        let limit = fact("charge_control_end_threshold").parse::<i64>().unwrap_or(0);
        let state = b.state(fact("status") == "Charging");
        self.head(u, d, "Battery", "", Vec::new());
        // The level itself, with the limit marked on it.
        let r = d.next(u.px(56.0));
        u.c.fill(r, grey(ROW));
        let (m, y, h) = (u.px(8.0), u.px(6.0), u.px(30.0));
        u.c.write_as(rect(r.x + m, r.y + y, r.w - 2 * m, h), &format!("{} %", b.charge()), 24.0, Kind::Bold, grey(WHITE), Align::Left);
        let sign = match state { "charging" => "battery-charging", "held" => "plug", _ => "" };
        if !sign.is_empty() {
            let (w, y) = (u.px(22.0), u.px(12.0));
            u.c.sign(rect(r.right() - m - w, r.y + y, w, w), sign, 22.0, grey(WHITE))
        }
        let h = u.px(6.0);
        let line = rect(r.x + m, r.bottom() - m - h, r.w - 2 * m, h);
        u.c.fill(line, grey(0x26262d));
        u.c.fill(rect(line.x, line.y, (line.w as f64 * (b.percent / 100.0).min(1.0)).round() as i32, h), grey(0xd4d4da));
        if limit > 0 && limit < 100 {
            let (w, more) = (u.px(2.0), u.px(3.0));
            u.c.fill(rect(line.x + (line.w as f64 * limit as f64 / 100.0).round() as i32 - w / 2, line.y - more, w, h + 2 * more), grey(WHITE))
        }
        let time = logic::duration(if b.unplugged { b.to_empty } else { b.to_full });
        let said = match state {
            "charging" => format!("Charging{}", if time.is_empty() { time } else { format!(" · done in {time}") }),
            "held" if limit > 0 && limit < 100 && b.percent < 99.0 => format!("Plugged in · charging stops at {limit} %"),
            "held" => "Plugged in · full".into(),
            _ => format!("On battery{}", if time.is_empty() { time } else { format!(" · {time} left") }),
        };
        self.words(u, d, &said, 0xa5a5ae, 12.0, 6.0, 6.0);
        self.modes(u, d);
        if limit > 0 && facts.contains_key("writable") {
            self.group(u, d, "Stop charging at");
            let r = d.next(u.px(28.0));
            for (v, r) in [60, 80, 90, 100].into_iter().zip(cells(r, u.gap, &[Cell::Share(1.0); 4])) {
                u.line(r, ("limit", v as u64), Line { text: &format!("{v} %"), middle: true, on: limit == v, ..Line::default() }, click(move |b| b.battery_stop(v)))
            }
        }
        self.group(u, d, "Details");
        let cycles = fact("cycle_count").parse::<i64>().unwrap_or(0);
        let all = [
            ("Now", if b.whole > 0.0 { format!("{:.1} of {:.1} Wh", b.energy, b.whole) } else { String::new() }),
            (if b.unplugged { "Uses" } else { "Receives" }, if b.rate.abs() > 0.05 { format!("{:.1} W", b.rate.abs()) } else { String::new() }),
            ("Health", if b.health > 0.0 { format!("{:.0} % of its first capacity", b.health) } else { String::new() }),
            ("Charges again below", if limit > 0 && limit < 100 { format!("{} %", fact("charge_control_start_threshold")) } else { String::new() }),
            ("Charge cycles", if cycles > 0 { cycles.to_string() } else { String::new() }),
            ("Voltage", fact("voltage_now").parse::<f64>().map_or(String::new(), |v| format!("{:.2} V", v / 1e6))),
            ("Model", [fact("manufacturer"), fact("model_name")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")),
        ];
        for (name, value) in all.iter().filter(|f| !f.1.is_empty()) {
            let r = d.next(u.px(24.0));
            u.c.fill(r, grey(ROW));
            u.c.write(rect(r.x + m, r.y, r.w - 2 * m, r.h), name, 11.0, grey(0x77777f), Align::Left);
            let w = r.w * 62 / 100;
            u.c.write_as(rect(r.right() - m - w, r.y, w, r.h), value, 11.0, Kind::Digits, grey(0xd4d4da), Align::Right);
        }
    }

    /// Clipboard: what was copied, newest first. One click or Enter pastes it, typing filters.
    fn clip_rows(&self) -> Vec<&Clip> {
        let q = find::plain(self.pages.text("clip").trim());
        self.clips.iter().filter(|c| q.is_empty() || find::plain(&c.text).contains(&q)).collect()
    }
    fn clip_tall(&self, c: &Clip) -> i32 {
        (if c.image.is_empty() { 28.0 } else { 60.0 } * self.geo.scale).round() as i32
    }
    fn clip_in_sight(&mut self) {
        let talls: Vec<i32> = self.clip_rows().iter().map(|c| self.clip_tall(c) + self.geo.gap).collect();
        let from: i32 = talls[..self.pages.clip_at.min(talls.len())].iter().sum();
        let own = talls.get(self.pages.clip_at).copied().unwrap_or(0) - self.geo.gap;
        let head = (32.0 * self.geo.scale).round() as i32 + self.geo.gap;
        let (all, room) = (talls.iter().sum::<i32>() - self.geo.gap, self.geo.sheet_most - head);
        let more = (all - room).max(0);
        let at = self.pages.scrolled("clips", more);
        self.pages.scroll.insert("clips", at.min(from).max(from + own - room).clamp(0, more));
    }
    fn draw_clips(&self, u: &mut Ui, d: &mut Down) {
        let one = u.px(32.0);
        let mut all = vec![Cell::Share(1.0), Cell::Own(one), Cell::Own(u.px(36.0))];
        if self.clips.is_empty() {
            all.remove(1);
        }
        let c = cells(d.next(one), u.gap, &all);
        u.field(c[0], "clip", Field { hint: "Clipboard", hint_color: WHITE, ..Field::default() });
        if !self.clips.is_empty() {
            u.tool(c[1], ("head-tool", 0), Tool { sign: "trash-2", ..Tool::default() }, click(|b| {
                b.clips.clear();
                b.run(&[&*b.me(), "clip", "clear"]);
                b.leave_page()
            }))
        }
        u.tool(*c.last().unwrap(), ("head-close", 0), Tool { sign: "x", ..Tool::default() }, click(|b| b.leave_page()));
        let rows = self.clip_rows();
        if rows.is_empty() {
            return self.group(u, d, if self.clips.is_empty() { "Nothing copied yet" } else { "Nothing with these words" });
        }
        let all = rows.iter().map(|c| self.clip_tall(c) + u.gap).sum::<i32>() - u.gap;
        let r = d.next(all.min(self.left(d, 0)));
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let mut y = self.slide(u, r, "clips", all);
        for (n, c) in rows.iter().enumerate() {
            let own = rect(r.x, y, r.w, self.clip_tall(c));
            y += own.h + u.gap;
            if own.bottom() <= r.y || own.y >= r.bottom() {
                continue;
            }
            let name = ("clip", key(&c.id));
            let (id, away) = (c.id.clone(), c.id.clone());
            let reserve = u.px(26.0);
            u.line(own, name, Line { text: if c.image.is_empty() { &c.text } else { "" }, reserve, marked: n == self.pages.clip_at, ..Line::default() }, click(move |b| b.clip_paste(&id)));
            if !c.image.is_empty() {
                let (m, up, h) = (u.px(8.0), u.px(3.0), u.px(54.0));
                if let Some(i) = self.icons.borrow_mut().get(&self.mail, &format!("file://{}", c.image), own.w - u.px(40.0), h) {
                    u.c.image(&i, own.x + m, own.y + up, 255)
                }
            }
            if u.over(name) {
                let w = u.px(28.0);
                u.glyph(rect(own.right() - w, own.y, w, own.h), ("clip-x", key(&c.id)), "x", 15.0, QUIET, click(move |b| b.clip_forget(&away)))
            }
        }
        u.c.clip = whole
    }
    /// Every notification that was not removed.
    fn draw_notes(&self, u: &mut Ui, d: &mut Down) {
        let mut own: Vec<Own> = vec![(if self.quiet { "bell-off" } else { "bell" }, "", self.quiet, click(|b| b.quiet = !b.quiet))];
        if !self.notes.is_empty() {
            own.push(("trash-2", "", false, click(|b| {
                b.notes_clear();
                b.leave_page()
            })))
        }
        self.head(u, d, if self.notes.is_empty() { "No notifications" } else { "Notifications" }, "", own);
        if self.notes.is_empty() {
            return;
        }
        let talls: Vec<i32> = self.notes.iter().rev().map(|n| super::view::note_tall(&mut u.c, n, d.r.w, 8)).collect();
        let all = talls.iter().sum::<i32>() + (talls.len() as i32 - 1) * u.gap;
        let r = d.next(all.min(self.left(d, 0)));
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let mut y = self.slide(u, r, "notes", all);
        for (n, h) in self.notes.iter().rev().zip(talls) {
            if y + h > r.y && y < r.bottom() {
                self.draw_note(u, n, rect(r.x, y, r.w, h), false, 8)
            }
            y += h + u.gap
        }
        u.c.clip = whole
    }
    /// One text decides everything. Presets write it, the codes explain it and add themselves.
    fn draw_dates(&self, u: &mut Ui, d: &mut Down) {
        // From the shortest to the longest in each group.
        const GROUPS: [(&str, &[&str]); 5] = [
            ("Time", &["HH:mm", "HH:mm:ss", "h:mm AP", "h:mm:ss AP"]),
            ("Time and date", &["HH:mm  ddd d", "HH:mm  d MMM", "HH:mm  ddd d MMM", "HH:mm:ss  ddd d MMM", "h:mm AP  ddd d MMM", "HH:mm  ddd d MMM yyyy", "HH:mm  dddd d MMMM", "HH:mm  dddd d MMMM yyyy"]),
            ("In numbers", &["HH:mm  dd/MM", "HH:mm  ddd dd/MM", "HH:mm  dd/MM/yy", "HH:mm  dd/MM/yyyy", "HH:mm:ss  dd/MM", "HH:mm:ss  dd/MM/yyyy", "HH:mm  yyyy-MM-dd", "h:mm AP  MM/dd/yyyy"]),
            ("Date first", &["ddd d  HH:mm", "d MMM  HH:mm", "ddd d MMM  HH:mm", "dd/MM/yyyy  HH:mm", "dddd d MMMM  HH:mm", "yyyy-MM-dd  HH:mm"]),
            ("Date only", &["ddd d MMM", "dd/MM/yyyy", "dddd d MMMM", "d MMMM yyyy"]),
        ];
        const CODES: [&str; 14] = ["d", "dd", "ddd", "dddd", "M", "MM", "MMM", "MMMM", "yy", "yyyy", "HH", "h AP", "mm", "ss"];
        self.head(u, d, "Date and time", "", Vec::new());
        let text = self.pages.text("date").to_string();
        let write = |f: &str| logic::write_date(f, &self.moment);
        let (r, m) = (d.next(u.px(40.0)), u.px(8.0));
        let shown = write(&text);
        // As large as its line allows.
        let size = (0..9).map(|n| 17.0 - n as f64).find(|s| u.c.width(&shown, *s, Kind::Bold) <= r.w - 2 * m).unwrap_or(9.0);
        u.c.write_as(rect(r.x + m, r.y, r.w - 2 * m, r.h), &shown, size, Kind::Bold, grey(WHITE), Align::Left);
        u.field(d.next(u.px(28.0)), "date", Field { hint: "Write codes from below", kind: Kind::Mono, ..Field::default() });
        // What is under it slides.
        let known = self.pages.inner.borrow().get("dates").copied().unwrap_or(0);
        let r = d.next(known.min(self.left(d, 0)));
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let y = self.slide(u, r, "dates", known);
        let mut l = Down::new(rect(r.x, y, r.w, r.h), u.gap);
        let one = u.px(24.0);
        for (name, all) in GROUPS {
            self.group(u, &mut l, name);
            // Two short ones share a line.
            for pair in logic::paired(all, |f| u.c.width(&write(f), 12.0, Kind::Plain) + u.px(18.0) > r.w / 2) {
                let line = l.next(one);
                for (f, r) in pair.iter().zip(cells(line, u.gap, &vec![Cell::Share(1.0); pair.len()])) {
                    let own = f.to_string();
                    u.line(r, ("date", key(f)), Line { text: &write(f), on: text.trim() == *f, ..Line::default() }, click(move |b| {
                        b.pages.set("date", &own);
                        b.letters("date")
                    }))
                }
            }
        }
        self.group(u, &mut l, "Codes · click to add");
        for pair in logic::paired(&CODES, |_| false) {
            let line = l.next(one);
            for (c, r) in pair.iter().zip(cells(line, u.gap, &[Cell::Share(1.0); 2])) {
                let (name, own) = (("code", key(c)), c.to_string());
                let over = u.over(name);
                u.c.fill(r, grey(if over { 0x212127 } else { ROW }));
                let (a, b) = (u.px(8.0), u.px(50.0));
                u.c.write_as(rect(r.x + a, r.y, b - a, r.h), c, 11.0, Kind::Mono, grey(if over { WHITE } else { 0xd4d4da }), Align::Left);
                u.c.write(rect(r.x + b, r.y, r.w - b - u.px(4.0), r.h), &write(c), 11.0, grey(0x77777f), Align::Left);
                // After a letter a space is needed, or two codes would be read as one.
                u.hit(r, name, Act::Click(click(move |b| {
                    let e = b.pages.fields.entry("date").or_default();
                    let joined = e.text[..e.at].ends_with(|c: char| c.is_ascii_alphabetic());
                    e.from = e.at;
                    b.write_in("date", &format!("{}{own}", if joined { " " } else { "" }))
                })))
            }
        }
        self.words(u, &mut l, "Spaces and : / - , stay as typed. Put words between quotes: 'week' d", 0x77777f, 11.0, 6.0, 6.0);
        u.c.clip = whole;
        let all = l.tall();
        self.pages.inner.borrow_mut().insert("dates", all);
        // (its height is known now: the panel is measured again with it)
        d.y += all.min(self.left(d, 0) + r.h) - r.h
    }
    /// Wi-Fi: one click joins a known or open network, a protected one asks for its password.
    fn draw_wifi(&self, u: &mut Ui, d: &mut Down) {
        let p = &self.pages;
        let (w, there) = (&p.wifi, !p.wifi.card.is_empty());
        let on = w.on;
        let own: Vec<Own> = if there { vec![("power", "", on, click(move |b| b.wifi_power(!on)))] } else { Vec::new() };
        self.head(u, d, if there || p.ticks == 0 { "Wi-Fi" } else { "No Wi-Fi card" }, if there && !w.allowed { "switched off on the computer" } else { "" }, own);
        let one = u.px(28.0);
        // Always the same height: networks come and go while one is being aimed at.
        let r = d.next(u.px(336.0).min(self.left(d, one + u.gap)));
        let extra = if p.asking.is_empty() { 0 } else { one + u.gap + if p.problem.is_empty() { 0 } else { u.px(24.0) + u.gap } };
        let all = w.list.len() as i32 * (one + u.gap) - u.gap + extra;
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let y = self.slide(u, r, "wifi", all);
        let mut l = Down::new(rect(r.x, y, r.w, r.h), u.gap);
        for n in &w.list {
            let (line, asked) = (l.next(one), p.asking == n.name);
            let value = if n.joining || p.joining == n.name { "connecting…" } else if n.connected { "connected" } else if !n.saved.is_empty() { "saved" } else if n.lock == Lock::Open { "open" } else { "" };
            let (own, y) = (n.clone(), line.y as f64 / u.c.scale);
            u.line(line, ("net", key(&n.name)), Line { sign: "wifi", faint: 1.0 - n.strength, text: &n.name, value, on: n.connected, ..Line::default() }, Rc::new(move |b, button| {
                let (a, c) = (own.clone(), own.clone());
                match button {
                    1 => b.wifi_pick(&own),
                    3 => {
                        let mut lines: Vec<(String, Do)> = vec![if own.connected { ("Disconnect".into(), Rc::new(|b: &mut Bar| b.wifi_leave()) as Do) } else { ("Connect".into(), Rc::new(move |b: &mut Bar| b.wifi_pick(&a))) }];
                        if !own.saved.is_empty() {
                            lines.push(("Forget".into(), Rc::new(move |b: &mut Bar| b.wifi_forget(&c))))
                        }
                        b.menu = Some(Menu { y, lines })
                    }
                    _ => {}
                }
            }));
            if asked {
                let c = cells(l.next(one), u.gap, &[Cell::Share(1.0), Cell::Own(u.px(36.0))]);
                let shown = p.shown;
                u.field(c[0], "password", Field { hint: "Password", secret: !shown, ..Field::default() });
                u.tool(c[1], ("eye", 0), Tool { sign: if shown { "eye-off" } else { "eye" }, ..Tool::default() }, click(|b| b.pages.shown = !b.pages.shown));
                if !p.problem.is_empty() {
                    let c = l.next(u.px(24.0));
                    let m = u.px(8.0);
                    u.c.write(rect(c.x + m, c.y, c.w - 2 * m, c.h), &p.problem, 11.0, grey(WHITE), Align::Left);
                }
            }
        }
        u.c.clip = whole;
        u.line(d.next(one), ("wifi-more", 0), Line { sign: "terminal", text: "Advanced", ..Line::default() }, click(|b| b.wifi_advanced()))
    }
    /// Bluetooth: one click connects, disconnects or pairs.
    fn draw_blue(&self, u: &mut Ui, d: &mut Down) {
        let p = &self.pages;
        let (b, there) = (&p.blue, !p.blue.adapter.is_empty());
        let on = b.on;
        let own: Vec<Own> = if there { vec![("power", "", on, click(move |b| b.blue_power(!on)))] } else { Vec::new() };
        let status = if !on { "" } else if !p.blue_step.is_empty() { p.blue_step } else if b.searching { "searching…" } else { "" };
        self.head(u, d, if there || p.ticks == 0 { "Bluetooth" } else { "No Bluetooth" }, status, own);
        let one = u.px(28.0);
        let r = d.next(u.px(224.0).min(self.left(d, one + u.gap)));
        let extra = (!p.blue_code_for.is_empty() as i32 + !p.blue_say.1.is_empty() as i32) * (one + u.gap);
        let all = (b.devices.len() as i32 * (one + u.gap) - u.gap + extra).max(0);
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let y = self.slide(u, r, "blue", all);
        let mut l = Down::new(rect(r.x, y, r.w, r.h), u.gap);
        for dev in &b.devices {
            let line = l.next(one);
            let has = |words: &[&str]| words.iter().any(|w| dev.kind.contains(w));
            let sign = if has(&["headset", "headphone", "audio"]) { "headphones" } else if has(&["mouse"]) { "mouse" } else if has(&["keyboard"]) { "keyboard" } else if has(&["phone"]) { "smartphone" } else if has(&["gaming", "joypad"]) { "gamepad-2" } else { "circle" };
            let confirm = p.blue_confirm.as_ref().filter(|(path, _)| path == &dev.path).map(|(_, code)| format!("accept {code:06}"));
            let busy = (p.pairing == dev.address).then_some(if p.blue_step.is_empty() { "pairing…" } else { p.blue_step });
            let value = if let Some(c) = &confirm { c.clone() } else if let Some(step) = busy { step.into() } else if dev.connected { dev.battery.map_or("connected".into(), |b| format!("{b} %")) } else if dev.paired { String::new() } else { "new".into() };
            let (own, y) = (dev.clone(), line.y as f64 / u.c.scale);
            u.line(line, ("dev", key(&dev.address)), Line { sign, text: &dev.name, value: &value, on: dev.connected || busy.is_some() || confirm.is_some(), ..Line::default() }, Rc::new(move |b, button| {
                let (a, c) = (own.clone(), own.clone());
                match button {
                    1 => b.blue_pick(&own),
                    3 => {
                        let label = if b.pages.pairing == own.address { "Cancel" } else if own.connected { "Disconnect" } else if own.paired { "Connect" } else { "Pair" };
                        let mut lines: Vec<(String, Do)> = vec![(label.into(), Rc::new(move |b: &mut Bar| b.blue_pick(&a)) as Do)];
                        if own.paired {
                            lines.push(("Forget".into(), Rc::new(move |b: &mut Bar| b.blue_forget(&c))))
                        }
                        b.menu = Some(Menu { y, lines })
                    }
                    _ => {}
                }
            }));
            if p.blue_say.0 == dev.path && !p.blue_say.1.is_empty() {
                let (c, m) = (l.next(one), u.px(8.0));
                u.c.fill(c, grey(BLOCK));
                u.c.write(rect(c.x + m, c.y, c.w - 2 * m, c.h), &p.blue_say.1, 11.0, grey(WHITE), Align::Left);
            }
            if p.blue_code_for == dev.path {
                let c = cells(l.next(one), u.gap, &[Cell::Share(1.0), Cell::Own(u.px(36.0))]);
                u.field(c[0], "blue_code", Field { hint: "Code", kind: Kind::Digits, ..Field::default() });
                u.tool(c[1], ("blue-ok", 0), Tool { sign: "arrow-right", ..Tool::default() }, click(|b| b.accept("blue_code")));
            }
        }
        u.c.clip = whole;
        if !p.problem.is_empty() {
            self.words(u, d, &p.problem, WHITE, 11.0, 4.0, 4.0);
        }
        u.line(d.next(one), ("blue-more", 0), Line { sign: "keyboard", text: "Pair with a code", ..Line::default() }, click(|b| {
            b.leave_page();
            b.run(&["blueman-manager"])
        }))
    }
    /// Keyboard shortcuts, read from the running configuration.
    fn draw_keys(&self, u: &mut Ui, d: &mut Down) {
        self.head(u, d, "Keyboard shortcuts", "", Vec::new());
        let one = u.px(24.0);
        let all = (self.shortcuts.len() as i32 * (one + u.gap) - u.gap).max(0);
        let r = d.next(all.min(self.left(d, 0)));
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        let y = self.slide(u, r, "keys", all);
        let mut l = Down::new(rect(r.x, y, r.w, r.h), u.gap);
        for (text, keys) in &self.shortcuts {
            let (c, m) = (l.next(one), u.px(8.0));
            u.c.fill(c, grey(ROW));
            let w = u.c.width(keys, 11.0, Kind::Plain);
            u.c.write(rect(c.right() - m - w, c.y, w + 1, c.h), keys, 11.0, grey(DIM), Align::Left);
            u.c.write(rect(c.x + m, c.y, c.w - w - 2 * m - u.px(6.0), c.h), text, 11.0, grey(IDLE), Align::Left);
        }
        u.c.clip = whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_are_walked_through() {
        let t = "un été, déjà";
        assert_eq!((word(t, 0, true), word(t, t.len(), false)), (2, "un été, ".len()));
        assert_eq!((word(t, 2, true), word(t, "un été, ".len(), false)), ("un été".len(), 3));
        assert_eq!((word("", 0, true), word("  ", 2, false)), (0, 0))
    }
    #[test]
    fn letters_replace_what_is_selected() {
        let mut p = Pages::default();
        p.focus_on("name", "https://a.fr", true);
        assert!(p.write("name", "bé", 99) && p.text("name") == "bé");
        let none = Mods::default();
        assert_eq!(p.press("name", Keysym::BackSpace, none), Some(true));
        assert_eq!(p.press("name", Keysym::Left, none), Some(false));
        assert!(p.write("name", "a\n", 3) && p.text("name") == "a b");
        assert_eq!((p.write("name", "zzz", 3), p.press("name", Keysym::F1, none)), (false, None))
    }
}
