//! What the bar knows, and how its rows follow what is open: spaces, pins, places, memory from one session to the next.
use super::core::{Clock, Hypr, Mail};
use super::find::{App, Choice, File, Heard, Hint, Past, Player, Stream, Talk};
use super::logic::{self, Area, Corner, Cross, Held, Item, Join, Kind, Line, Saved, Side, Tab, Turned, Win};
use super::view::Geo;
use crate::screen::{text::Text, wl};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// Moments the bar waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum T {
    InSight, Propose, FileWait, DraftEnd, SpaceHold, WalkEnd, WalkShow, OldPins, ClosedEnd, UndoEnd, Remember, StartEnd, Reopen, Calm, Pairing,
    OpeningEnd, FlashEnd, Reloading, DetachEnd, GridAgain, FloatHold, PushAgain, PushSoon, Strays, Grab, LowSoon, LowWatch, LowRead,
    LowHold, Hold, EdgeScroll, SoundNext, Tuck, Left, Stepping, NumbersEnd, FillHold, RoomSoon, EdgeRate, ClosingEnd, ChromeStart, LastMinute, Titles,
    Read, Heart, Hush, Airing, Aired, Status, Settled, ResizeRate, Taken, Levels, OptionsEnd, SashRest, Tick, DeckTick, NoteLife(u32), ZoomRest, Filling, PanelTick, Ages, DateRest, Warm(u8), Follow,
}
pub type Done = Box<dyn FnOnce(&mut Bar, String)>;
pub type Then = Box<dyn FnOnce(&mut Bar)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    pub id: String,
    pub name: String,
}
/// A page of the bar: its height set by hand (or 0) and the width of the bar then; the shape of what keeps its own, as a height
/// for a width of 1; a video or a game on the full screen of its page, as a width for a height of 1, or 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Low {
    pub height: f64,
    pub wide: f64,
    pub shape: f64,
    pub fill: f64,
}
pub struct Naming {
    pub hint: &'static str,
    pub done: Done,
}
pub struct Detaching {
    pub known: Vec<String>,
    /// The tab and the window it leaves; none: any new window will do.
    pub tab: Option<(i64, i64)>,
    pub placed: String,
    pub done: Done,
}
pub struct Walk {
    pub keys: Vec<String>,
    pub at: usize,
    pub shown: bool,
}
#[derive(Clone, Debug)]
pub struct Grab {
    pub address: String,
    pub mode: Corner,
    pub px: f64,
    pub py: f64,
    pub from: Area,
    pub now: Area,
}
pub struct Relow {
    pub key: String,
    pub height: f64,
    pub wide: f64,
    pub front: bool,
}
/// Where the dragged row would land.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mark {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub framed: bool,
}

pub struct Bar {
    // ---- What it works with
    pub wl: wl::Wl,
    pub text: std::cell::RefCell<Text>,
    pub hypr: Hypr<Bar>,
    pub mail: Mail<Bar>,
    pub clock: Clock<T>,
    pub later: Vec<(&'static str, Then)>,
    pub bridge: Option<Arc<crate::chrome::bridge::Bridge>>,
    pub lamps: std::sync::mpsc::Sender<crate::system::machine::Lit>,
    pub system: &'static crate::system::machine::System,
    pub personal: bool,
    pub session: String,
    pub memory: std::path::PathBuf,
    pub nice: Option<String>,
    pub geo: Geo,
    pub over: Hover,
    /// What answers on each surface.
    pub faces: HashMap<wl::Id, Vec<super::ui::Hit>>,
    pub session_bus: crate::system::bus::Bus,
    pub system_bus: crate::system::bus::Bus,
    /// The icons of old programs.
    pub x11: crate::system::tray::Tray,
    // ---- What is open
    pub tabs: Vec<Tab>,
    pub popups: Vec<Tab>,
    pub windows: Vec<Win>,
    pub windows_text: String,
    pub map: HashMap<i64, String>,
    pub order: Vec<String>,
    pub all: Vec<Item>,
    pub items: Vec<Item>,
    pub online: bool,
    pub settings_loaded: bool,
    pub workspaces: Vec<String>,
    pub used: HashMap<String, i64>,
    // ---- Its shape
    pub expanded: bool,
    pub width: f64,
    pub sizing: bool,
    pub filled: bool,
    pub filled_back: String,
    pub cleared: bool,
    pub edge_wanted: f64,
    pub width_before: f64,
    pub room_given: f64,
    pub room_refused: bool,
    pub room_asked: f64,
    pub room_late: bool,
    pub numbers: bool,
    pub held_since: f64,
    pub scroll: f64,
    pub glue_scroll: f64,
    // ---- Places and spaces
    pub gap_at: String,
    pub gap_count: usize,
    pub spaces: Vec<Space>,
    pub space: String,
    pub home_of: HashMap<String, String>,
    pub recent: Vec<String>,
    pub last_active: String,
    pub blank: bool,
    /// Every row in the order they were last on the screen, the floating ones too; recent: without those.
    pub seen: Vec<String>,
    pub walk: Option<Walk>,
    pub stepped: String,
    pub locked: HashSet<String>,
    pub old_pins: Vec<(String, String, String)>,
    pub brought: HashMap<String, f64>,
    pub closed: Vec<Saved>,
    // ---- Memory
    pub waiting: Vec<Saved>,
    pub placed: HashMap<String, Saved>,
    pub known: HashSet<String>,
    pub starting: bool,
    pub start_wait: u64,
    pub closing: bool,
    pub soon: bool,
    pub pairs: Vec<Join>,
    pub refloat: Vec<(String, [f64; 4], bool)>,
    pub relow: Vec<Relow>,
    pub wanted: String,
    pub pending: String,
    // ---- Together, floating, in the bar
    pub detaching: Option<Detaching>,
    pub turned: Turned,
    pub settling: f64,
    pub fit_late: bool,
    pub grid_tried: String,
    pub last_float: String,
    pub over_bar: HashMap<String, i64>,
    pub welcomed: HashSet<String>,
    pub pushed: HashMap<String, (f64, u32)>,
    pub grab: Option<Grab>,
    pub grab_asked: bool,
    pub lows: HashMap<String, Low>,
    pub low_key: String,
    pub low_spot: usize,
    pub low_pulled: bool,
    pub low_tabs: HashSet<i64>,
    pub low_placed: HashMap<String, [i64; 4]>,
    pub low_back: HashMap<String, (u32, f64)>,
    pub low_floor: HashMap<String, (f64, f64)>,
    pub low_asked: HashMap<String, f64>,
    pub low_read: HashMap<String, String>,
    pub low_reading: bool,
    pub low_watch: u32,
    pub asked_shape: HashMap<i64, i64>,
    pub stack_held: Option<(f64, f64, f64)>,
    pub held: Vec<Held>,
    pub held_lines: Vec<Line>,
    pub held_bar: Option<f64>,
    pub held_edges: HashMap<String, f64>,
    pub cross_held: Option<Vec<Cross>>,
    pub lit_lines: Vec<String>,
    pub settled_left: u32,
    // ---- Dragging a row
    pub drag: Option<Item>,
    pub drag_at: (f64, f64),
    pub drag_out: Option<(f64, f64)>,
    pub drop_index: usize,
    pub drop_mark: Option<Mark>,
    pub drop_out: bool,
    pub over_key: String,
    pub merge_key: String,
    pub over_space: String,
    pub over_low: bool,
    pub low_index: usize,
    pub low_mark: Option<Mark>,
    // ---- Typing and choosing
    pub page: &'static str,
    pub came_from: &'static str,
    pub paged: bool,
    pub editing: bool,
    pub new_tab: bool,
    pub listing: bool,
    pub naming: Option<Naming>,
    pub query: String,
    pub choice: i64,
    pub choices: Vec<Choice>,
    pub apps: Rc<Vec<App>>,
    pub usual: Vec<String>,
    pub past: Past,
    pub hints: Vec<Hint>,
    pub projects: Vec<File>,
    pub files: Vec<File>,
    pub files_busy: bool,
    pub talk: Option<Talk>,
    pub talk_shown: bool,
    /// The letters the choices were made for, and what was chosen for them until now.
    pub choices_of: String,
    pub habits: super::guess::Habits,
    pub asking: bool,
    pub fold_back: bool,
    pub clicked_away: bool,
    pub opening: Option<Vec<i64>>,
    /// The new tab of "+": a row and bare ground, nothing of Chrome yet. Empty while its field waits for something, then the name of
    /// what is going to take its place.
    pub draft: Option<String>,
    /// The empty windows of Chrome that wait out of sight and the page in each; the one that was just given a page.
    pub spares: Vec<(Win, i64)>,
    pub taken: Option<String>,
    /// Those that Chrome is writing over right now, and those where it is done, since when (air() in place.rs).
    pub airing: Vec<String>,
    pub said: Vec<String>,
    pub aired: HashMap<String, f64>,
    /// When each window of Chrome was last given a key that means nothing (hush() in place.rs).
    pub hushed: HashMap<String, f64>,
    pub taking: bool,
    pub options: String,
    pub menu: Option<super::view::Menu>,
    pub pending_power: String,
    // ---- What plays
    pub players: Vec<Player>,
    pub streams: Vec<Stream>,
    pub heard: HashMap<String, Heard>,
    pub heard_rest: Vec<Heard>,
    pub decks: HashSet<String>,
    pub asked_sound: HashMap<i64, String>,
    pub sound_next: Option<Value>,
    pub unseen: Option<(i64, i64)>,
    /// Pages alone in their window, out of sight, and since when.
    pub left: Vec<(i64, std::time::Instant)>,
    pub sounds: super::pulse::Sounds,
    pub flashed: &'static str,
    // ---- The system
    pub kelvin: i64,
    pub light: Option<i64>,
    pub key_light: Option<(i64, i64)>,
    pub status: (bool, bool, Option<bool>, bool, bool),
    pub terminal_ready: bool,
    pub recording: Option<u32>,
    pub screens: Vec<(String, i64)>,
    pub clips: Vec<super::pages::Clip>,
    pub format: String,
    pub moment: logic::Moment,
    pub battery: super::power::Battery,
    pub warned: i64,
    pub shortcuts: Vec<(String, String)>,
    pub notes: Vec<super::session::Note>,
    pub fresh: Vec<u32>,
    pub quiet: bool,
    /// All the icons that were told, then those that are shown.
    pub entries: Vec<super::session::Entry>,
    pub tray: Vec<super::session::Entry>,
    pub old_tray: Vec<(u32, String)>,
    pub menu_due: f64,
    pub menus: HashSet<String>,
    pub active_message: String,
    pub icons: std::cell::RefCell<super::icons::Icons>,
    pub pages: super::pages::Pages,
    pub before: Before,
    /// How long the last turn took: what follows from it, then its picture.
    pub times: (f64, f64),
    pub gone: bool,
}
/// What the pointer is on, and what it holds.
#[derive(Default)]
pub struct Hover {
    pub on: Option<wl::Id>,
    /// In whole pixels of that surface.
    pub at: (f64, f64),
    /// What is under it, from the top.
    pub names: Vec<super::ui::Name>,
    pub held: Option<super::ui::Hit>,
    pub held_on: Option<wl::Id>,
    pub button: u8,
    /// It was let go where it was taken.
    pub inside: bool,
    /// Where it was taken, the value that is being pulled, the width of the bar then.
    pub start: (f64, f64),
    pub value: Option<f64>,
    pub wide: f64,
    pub last_click: Option<(super::ui::Name, f64)>,
    /// The page that was there before the press on a row opened another one.
    pub before: Option<Item>,
    /// That press is still going on. The compositor takes the button away from the bar when it changes the view, and says at once that
    /// it is up: the shortcut "click" tells when it really is.
    pub quick: bool,
    /// When that shortcut was last heard, and whether the pointer has left the bar since the press.
    pub clicked: f64,
    pub far: bool,
    /// It rests on a line that can be pulled.
    pub sash: bool,
    pub rim: f64,
    /// Light and sound of a narrow bar: the pointer is on them, was for a while, or a click keeps them.
    pub levels: bool,
    pub near: bool,
    pub kept: bool,
    /// Pages shown together that light up together.
    pub view: Option<i64>,
    /// The row under the one that is dragged, and since when.
    pub fills: String,
    pub since: f64,
}
/// Values whose change has consequences.
#[derive(Clone, Default, PartialEq)]
pub struct Before {
    pub active_row: String,
    pub options: String,
    pub spaces: Vec<Space>,
    pub expanded: bool,
    pub focused: String,
    pub page: &'static str,
    pub needs: bool,
    pub room: Area,
    pub narrow: f64,
    pub sizing: bool,
    pub pulled: bool,
    pub front: String,
    pub low_key: String,
    pub spots: Vec<super::view::Spot>,
    pub choosing: bool,
    pub query: String,
    pub charge: (i64, bool),
    pub x11: bool,
    pub tabs: usize,
    pub levels: bool,
    pub format: String,
    pub unseen: Option<(i64, i64)>,
    pub lonely: Vec<i64>,
}

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}
pub fn valid(address: &str) -> bool {
    address.strip_prefix("0x").is_some_and(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_hexdigit()))
}
pub fn win(address: &str) -> String {
    format!("window=\"address:{address}\"")
}
pub fn focus_call(address: &str) -> String {
    format!("hl.dsp.focus({{{}}})", win(address))
}
pub fn move_call(address: &str, view: &str, follow: bool) -> String {
    format!("hl.dsp.window.move({{workspace={view},{},follow={follow}}})", win(address))
}
pub const EMPTY: &str = "\"emptynm\"";
/// The row of the new tab, an empty place like those of Super+3 for all that moves rows.
pub const DRAFT: &str = "gapnew";
pub fn empty_view() -> String {
    "hl.dsp.focus({workspace=\"emptynm\"})".into()
}
/// A view of its own for a window, until the compositor tells the real one.
pub fn own_view(address: &str) -> i64 {
    -1000 - i64::from_str_radix(&address[address.len().saturating_sub(6)..], 16).unwrap_or(0)
}

impl Bar {
    pub fn later(&mut self, name: &'static str, f: impl FnOnce(&mut Bar) + 'static) {
        self.later.retain(|l| l.0 != name);
        self.later.push((name, Box::new(f)))
    }
    // ---- Programs ---------------------------------------------------------------------------
    pub fn run<S: AsRef<str>>(&self, args: &[S]) {
        let mut all: Vec<&str> = self.nice.as_deref().map_or(vec![], |n| vec!["nice", "-n", n]);
        all.extend(args.iter().map(AsRef::as_ref));
        super::jobs::detached(&all)
    }
    pub fn me(&self) -> String {
        super::jobs::me()
    }
    pub fn terminal(&self, command: &[String]) {
        let all: Vec<String> = [if self.terminal_ready { "footclient" } else { "foot" }.to_string()].into_iter().chain(command.iter().cloned()).collect();
        self.run(&all)
    }
    pub fn dispatch(&mut self, calls: Vec<String>) {
        if !calls.is_empty() {
            let still = self.air_still();
            let all: Vec<String> = calls.iter().chain(&still).map(|c| format!("hl.dispatch({c})")).collect();
            self.hypr.ask(&format!("eval {}", all.join(" ")), |_, _| {})
        }
    }
    pub fn launch(&mut self, a: &App) {
        self.setting(json!({"op": "count_app", "id": a.id}));
        if a.id == "google-chrome" {
            // Chosen in a new tab, it is Chrome itself that is wanted, with its own first page.
            return match (self.draft.is_some(), self.online) {
                (_, false) => {
                    self.opens(&a.name);
                    self.page = "";
                    self.end_edit();
                    self.start_chrome("")
                }
                (true, _) => self.fresh_page("chrome://newtab/", &a.name),
                _ => self.new_page(),
            };
        }
        self.opens(&a.name);
        self.page = "";
        self.end_edit();
        if a.id == "foot" {
            self.terminal(&[])
        } else if a.terminal {
            self.terminal(&a.command)
        } else {
            // Among the applications, not in the session of the desktop, which comes first on the processor.
            let scope: &[&str] = if self.personal { &["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--"] } else { &[] };
            let all: Vec<String> = scope.iter().map(|s| s.to_string()).chain(a.command.iter().cloned()).collect();
            self.run(&all)
        }
    }
    // ---- What is where ------------------------------------------------------------------------
    pub fn find(&self, key: &str) -> Option<Item> {
        self.all.iter().find(|i| i.key == key).cloned()
    }
    pub fn win_at(&self, address: &str) -> Option<&Win> {
        self.windows.iter().find(|w| w.address == address)
    }
    pub fn win_of(&self, i: &Item) -> Option<&Win> {
        self.win_at(&i.address)
    }
    pub fn focused(&self) -> Option<&Win> {
        if self.blank { None } else { logic::focused(&self.windows) }
    }
    pub fn active_tab(&self) -> Option<&Tab> {
        let f = &self.focused()?.address;
        self.tabs.iter().find(|t| t.pane && self.map.get(&t.window) == Some(f))
    }
    pub fn glued(&self) -> Vec<&Item> {
        self.items.iter().filter(|i| i.low > 0.0).collect()
    }
    pub fn listed(&self) -> Vec<&Item> {
        self.items.iter().filter(|i| i.low == 0.0 && (!i.gap() || self.blank && i.key == self.gap_at || i.key == DRAFT && self.draft.is_some())).collect()
    }
    /// Those that take the main part of the screen, one after the other.
    pub fn pages(&self) -> Vec<&Item> {
        self.items.iter().filter(|i| !i.gap() && i.free()).collect()
    }
    pub fn here(&self, i: &Item) -> bool {
        let own = |i: &Item| self.home_of.get(&i.key) == Some(&self.space);
        own(i) || i.view.is_some() && self.all.iter().any(|o| o.view == i.view && own(o))
    }
    pub fn floats(&self) -> Vec<&Item> {
        self.all.iter().filter(|i| i.hover && (i.kept || self.spaces.len() < 2 || self.here(i))).collect()
    }
    pub fn current(&self) -> Option<Item> {
        self.items.iter().find(|i| i.active).or(self.all.iter().find(|i| i.low > 0.0 && i.active)).cloned()
    }
    /// The last page seen on the main part of the screen, other than this one.
    pub fn last_item(&self, except: &str) -> Option<Item> {
        let pages = self.pages();
        self.recent.iter().filter(|k| *k != except).find_map(|k| pages.iter().find(|i| i.key == *k)).map(|i| (*i).clone())
    }
    /// The page on screen, or the one behind a floating page.
    pub fn back_item(&self) -> Option<Item> {
        self.current().filter(Item::free).or_else(|| self.items.iter().find(|i| i.shown && i.free()).cloned()).or_else(|| self.last_item(""))
    }
    /// Is there no room in this view for one more?
    pub fn full(&self, view: Option<i64>, item: Option<&str>) -> bool {
        view.is_some() && self.all.iter().filter(|o| o.view == view && o.free() && Some(&*o.key) != item).count() > 3
    }
    pub fn group_of(&self, i: &Item) -> Vec<Item> {
        if i.view.is_none() { vec![i.clone()] } else { self.all.iter().filter(|o| o.view == i.view && o.free()).cloned().collect() }
    }

    // ---- The rows ------------------------------------------------------------------------------
    pub fn refresh(&mut self) {
        // The window that was waiting has its page: known at once, whatever its title still says.
        if let Some(a) = self.taken.clone().filter(|a| self.win_at(a).is_some() && !self.map.values().any(|m| m == a)) {
            let fresh = self.opening.as_ref().and_then(|o| self.tabs.iter().find(|t| !o.contains(&t.id) && !self.map.contains_key(&t.window)));
            if let Some(window) = fresh.map(|t| t.window) {
                self.map.insert(window, a);
                self.blank = false
            }
        }
        // (without Chrome's list yet, the pairs known before a restart are kept)
        if !self.tabs.is_empty() || !self.starting {
            self.map = logic::map_windows(&self.tabs, &self.windows, &self.map)
        }
        if self.drag.is_some() {
            return;
        }
        let mut next = self.build();
        let mut back: Option<String> = None;
        // Rows that were there before a restart, or before a close that is being undone.
        if !self.waiting.is_empty() {
            let mut rows = std::mem::take(&mut self.waiting);
            let found = logic::recall(&mut rows, &next, &self.known);
            self.waiting = rows;
            if !found.is_empty() {
                self.decks.extend(found.iter().filter(|f| f.1.deck).map(|f| f.0.clone()));
                self.placed.extend(found.iter().map(|f| (f.0.clone(), f.1.clone())));
                if self.starting {
                    let rank = |k: &String| self.placed.get(k).map_or(1e6, |p| p.n);
                    self.order.sort_by(|a, b| rank(a).total_cmp(&rank(b)))
                } else {
                    for (k, r) in &found {
                        self.order = logic::moved(&self.order, k, r.n as usize);
                        if r.low > 0.0 {
                            let (k, low) = (k.clone(), r.low);
                            self.later("low", move |b| if let Some(i) = b.find(&k) { b.low_put(&i, low, -2, 0.0) })
                        } else if !r.pin {
                            back = Some(k.clone())
                        }
                    }
                }
                next = self.build()
            }
        }
        // What opens while an empty place is on screen takes that place.
        if !self.gap_at.is_empty() && !self.starting {
            if let Some(a) = next.iter().find(|i| !i.gap() && !i.hover && !self.known.contains(&i.key)).map(|i| i.key.clone()) {
                let gap = std::mem::take(&mut self.gap_at);
                self.order = self.order.iter().filter(|k| **k != a).map(|k| if *k == gap { a.clone() } else { k.clone() }).collect();
                self.draft = None;
                next = self.build()
            }
        }
        // Something that was already open came up instead.
        if self.draft.is_some() && !self.blank {
            self.forget_draft();
            next = self.build()
        }
        // In the bar: after all the others, with their pages.
        let (low, mut next): (Vec<Item>, Vec<Item>) = next.into_iter().partition(|i| self.lows.contains_key(&i.key));
        next.extend(low);
        self.order = next.iter().map(|i| i.key.clone()).collect();
        // Pinned: an ordinary row that cannot be closed.
        for i in &mut next {
            i.locked = self.locked.contains(&i.key) || self.placed.get(&i.key).is_some_and(|p| p.pin);
            let l = self.lows.get(&i.key);
            i.low = l.map_or(0.0, |l| l.height.round().max(1.0));
            i.low_wide = if i.low > 1.0 { l.unwrap().wide } else { 0.0 };
            i.deck = self.decks.contains(&i.key)
        }
        // (a page that comes back has no address at first: it is recognised a moment later)
        let (mut homes, mut seen) = (HashMap::new(), HashSet::new());
        for i in &next {
            let p = self.placed.get(&i.key);
            let old = p.filter(|_| !self.known.contains(&i.key)).map(|p| &p.home).or(self.home_of.get(&i.key));
            homes.insert(i.key.clone(), self.home(old.map_or("", |h| h)));
            if (!self.starting || p.is_some()) && !(!self.waiting.is_empty() && i.tab() && i.url.is_empty()) {
                seen.insert(i.key.clone());
            }
        }
        if !self.starting && !self.closing && self.online {
            let gone: Vec<(usize, Item)> = self.all.iter().enumerate().filter(|(_, i)| i.tab() && !homes.contains_key(&i.key)).map(|(n, i)| (n, i.clone())).collect();
            gone.into_iter().for_each(|(n, i)| self.page_closed(n, &i))
        }
        if self.blank {
            next.iter_mut().filter(|i| i.low == 0.0).for_each(|i| (i.active, i.shown) = (false, false))
        }
        self.locked = next.iter().filter(|i| i.locked).map(|i| i.key.clone()).collect();
        (self.home_of, self.known, self.all) = (homes, seen, next);
        if !self.starting {
            self.placed.clear()
        }
        self.follow();
        let mut mine: Vec<Item> = self.all.iter().filter(|i| i.kept || i.low > 0.0 || self.spaces.len() < 2 || self.here(i)).cloned().collect();
        let spare = logic::trailing(&mine, &self.gap_at);
        if spare > 0 {
            let spare: Vec<Item> = mine.split_off(mine.len() - spare);
            let stays = |k: &str| !spare.iter().any(|s| s.key == k);
            self.order.retain(|k| stays(k));
            self.all.retain(|i| stays(&i.key))
        }
        mine.iter_mut().enumerate().for_each(|(n, i)| i.place = n);
        for m in &mine {
            if let Some(i) = self.all.iter_mut().find(|i| i.key == m.key) {
                i.place = m.place
            }
        }
        self.items = mine;
        (self.heard, self.heard_rest) = super::find::playing(&self.all, &self.players, &self.streams, &|a| self.windows.iter().find(|w| w.address == a).map_or(0, |w| w.pid));
        self.settle_detach();
        self.low_follow();
        if self.starting && self.waiting.is_empty() && self.start_wait != 50 {
            self.start_end(50)
        }
        self.note();
        // A page asked for here is shown by the bar itself, whatever Chrome manages to focus.
        let asked = self.opening.as_ref().and_then(|o| self.all.iter().find(|i| i.tab() && !o.contains(&i.id))).filter(|i| valid(&i.address)).map(|i| (i.key.clone(), i.active));
        if let Some((key, active)) = asked {
            self.opening = None;
            if !active {
                back = Some(key)
            }
        }
        if let Some(i) = back.and_then(|k| self.find(&k)) {
            self.open(&i)
        }
    }
    fn build(&mut self) -> Vec<Item> {
        // (the window that has just been taken is no row before its page is told)
        let early = self.taken.as_ref().filter(|a| !self.map.values().any(|m| m == *a));
        let next = match early {
            Some(a) => logic::build_items(&self.tabs, &self.windows.iter().filter(|w| w.address != *a).cloned().collect::<Vec<_>>(), &self.map, &self.order),
            None => logic::build_items(&self.tabs, &self.windows, &self.map, &self.order),
        };
        self.order = next.iter().map(|i| i.key.clone()).collect();
        next
    }

    // ---- Empty places -------------------------------------------------------------------
    /// Super+3 with fewer rows makes a third place; it goes away again if nothing is opened there.
    pub fn pad(&mut self, index: usize) -> Vec<String> {
        let keys: Vec<String> = self.items.iter().map(|i| i.key.clone()).collect();
        let (at, mut n) = (now() as u64, self.gap_count);
        let out = logic::padded(&keys, index, || { n += 1; format!("gap{at:x}-{n}") });
        self.gap_count = n;
        out
    }
    pub fn go_place(&mut self, index: usize) {
        if let Some(i) = self.items.get(index).cloned() {
            return self.open(&i);
        }
        // Too early: the rows are not known yet.
        if self.starting && self.items.is_empty() {
            return;
        }
        let keys = self.pad(index);
        self.order_first(&keys);
        self.open_gap(&keys[index])
    }
    pub fn order_first(&mut self, keys: &[String]) {
        let rest: Vec<String> = self.order.iter().filter(|k| !keys.contains(k)).cloned().collect();
        self.order = [keys, &rest].concat()
    }
    pub fn open_gap(&mut self, key: &str) {
        if key == DRAFT {
            return self.new_page();
        }
        self.forget_draft();
        self.page = "";
        self.end_edit();
        self.gap_at = key.into();
        if !self.blank {
            self.blank = true;
            self.dispatch(vec![empty_view()])
        }
        self.refresh();
        self.edit(true)
    }
    pub fn remove_gap(&mut self, key: &str) {
        if key == DRAFT && self.draft.is_some() {
            return self.drop_draft();
        }
        self.order.retain(|k| k != key);
        let back = if self.gap_at == key { self.last_item("") } else { None };
        if self.gap_at == key {
            self.gap_at.clear()
        }
        match back {
            Some(i) => self.open(&i),
            None => self.refresh(),
        }
    }

    // ---- A new tab, before anything is in it ----------------------------------------------
    /// "+": at once a row, bare ground and the keyboard in the field, without waiting for anybody. A page, an application or a file
    /// can be chosen there; the first one that opens takes the place. On an empty place already: that one is used.
    pub fn new_page(&mut self) {
        if !self.expanded {
            (self.expanded, self.fold_back) = (true, true)
        }
        self.page = "";
        if self.blank && self.gap_at == DRAFT {
            self.draft = Some(String::new())
        } else if !self.blank || self.gap_at.is_empty() {
            let fold = std::mem::take(&mut self.fold_back);
            self.drop_page();
            self.fold_back = fold;
            self.lay_draft("");
            self.dispatch(vec![empty_view()]);
            self.refresh()
        }
        self.type_address()
    }
    pub fn lay_draft(&mut self, said: &str) {
        self.order.retain(|k| k != DRAFT);
        self.order.push(DRAFT.into());
        (self.filled, self.cleared, self.blank) = (false, false, true);
        self.gap_at = DRAFT.into();
        self.draft = Some(said.into());
        if !said.is_empty() { self.clock.restart(T::DraftEnd, 20000) }
    }
    /// Something was chosen: if a new tab is there, it waits for it under its name, and no longer goes away by itself.
    pub fn opens(&mut self, said: &str) {
        if self.draft.is_some() && !said.is_empty() {
            self.draft = Some(said.into());
            self.clock.restart(T::DraftEnd, 20000)
        }
    }
    pub fn forget_draft(&mut self) {
        if self.draft.take().is_some() {
            self.clock.stop(T::DraftEnd);
            self.order.retain(|k| k != DRAFT);
            if self.gap_at == DRAFT { self.gap_at.clear() }
        }
    }
    /// Nothing was chosen: no trace of it, and the page of before is back.
    pub fn drop_draft(&mut self) {
        if self.draft.is_none() {
            return;
        }
        self.forget_draft();
        let page = std::mem::take(&mut self.page);
        match self.last_item("").filter(|_| self.blank) {
            Some(i) => self.open(&i),
            None => {
                self.end_edit();
                self.refresh()
            }
        }
        self.page = page
    }

    // ---- Spaces: named groups of rows ------------------------
    /// (their list arrives a moment after the rows)
    fn home(&self, id: &str) -> String {
        if !id.is_empty() && (!self.settings_loaded || self.spaces.iter().any(|s| s.id == id)) { id.into() } else { self.space.clone() }
    }
    pub fn spaces_changed(&mut self) {
        if !self.spaces.iter().any(|s| s.id == self.space) {
            self.space = self.spaces.first().map_or(String::new(), |s| s.id.clone())
        }
        self.refresh()
    }
    /// The space on screen is the one of the active page. While changing, late news about the old page are ignored.
    fn follow(&mut self) {
        let active = self.all.iter().find(|i| i.active).cloned();
        let Some(now) = active else { return };
        let low = now.low > 0.0;
        if self.filled && !low && !self.sizing && !self.blank && !self.clock.on(T::FillHold) {
            (self.filled, self.cleared) = (false, false)
        }
        if self.starting || self.clock.on(T::SpaceHold) || now.key == self.last_active {
            return;
        }
        let gone = !self.last_active.is_empty() && !self.all.iter().any(|i| i.key == self.last_active);
        self.last_active = now.key.clone();
        self.clock.restart(T::Hush, 100);
        if !low {
            let homes = &self.home_of;
            self.seen.retain(|k| *k != now.key && homes.contains_key(k));
            self.seen.insert(0, now.key.clone())
        }
        if now.hover {
            self.last_float = now.key;
            return;
        }
        if low {
            return;
        }
        // The last page was closed and something of another space came up: stay here.
        let away = self.spaces.len() > 1 && self.home_of.get(&now.key) != Some(&self.space);
        if away && gone && !self.blank {
            let id = self.space.clone();
            return self.later("space", move |b| b.go_space(&id, true));
        }
        let homes = &self.home_of;
        self.recent.retain(|k| *k != now.key && homes.contains_key(k));
        self.recent.insert(0, now.key.clone());
        if away {
            self.space = self.home_of[&now.key].clone()
        }
    }
    /// Alt+Tab, as everywhere: a panel with the icon and the title of each row, the floating ones too, in the order they were last seen;
    /// those not seen yet follow. Each Tab goes one further while the key is held, Shift one back, and the one where it is let go
    /// opens. A short press is the page before, without the panel.
    pub fn tab_step(&mut self, by: i64) {
        match &mut self.walk {
            Some(w) => w.shown = true,
            None => {
                let rows: Vec<String> = self.items.iter().filter(|i| !i.gap() && i.low == 0.0).map(|i| i.key.clone()).collect();
                // (the one that was just chosen may not be on the screen yet)
                let now = if self.stepped.is_empty() { self.current().filter(|i| i.low == 0.0).map_or(String::new(), |i| i.key) } else { self.stepped.clone() };
                self.walk = Some(Walk { keys: logic::last_seen(&now, &self.seen, &rows), at: 0, shown: false });
                self.clock.restart(T::WalkShow, 120)
            }
        }
        // One that was closed meanwhile is passed.
        let w = self.walk.as_mut().unwrap();
        let n = w.keys.len() as i64;
        for _ in 0..n {
            w.at = (w.at as i64 + by).rem_euclid(n) as usize;
            if self.items.iter().any(|i| i.key == w.keys[w.at]) { break }
        }
        // (if the key was let go and nobody said so)
        self.clock.restart(T::WalkEnd, 20000)
    }
    pub fn tab_end(&mut self) {
        [T::WalkEnd, T::WalkShow].into_iter().for_each(|t| self.clock.stop(t));
        let Some(w) = self.walk.take() else { return };
        let Some(item) = self.items.iter().find(|i| i.key == w.keys[w.at]).cloned() else { return };
        if w.at == 0 { return }
        self.stepped = item.key.clone();
        self.clock.restart(T::Stepping, 400);
        self.open(&item)
    }
    pub fn go_space(&mut self, id: &str, again: bool) {
        if id == self.space && !again && !self.blank {
            return;
        }
        self.forget_draft();
        self.gap_at.clear();
        self.page = "";
        self.end_edit();
        self.space = id.into();
        self.clock.restart(T::SpaceHold, 400);
        let mine: Vec<&Item> = self.all.iter().filter(|i| i.free() && !i.gap() && self.home_of.get(&i.key).is_some_and(|h| h == id)).collect();
        let item = self.recent.iter().find_map(|k| mine.iter().find(|m| m.key == *k)).or(mine.first()).map(|i| (*i).clone());
        if let Some(i) = item {
            self.open(&i);
            self.last_active = i.key;
            return;
        }
        self.blank = true;
        self.dispatch(vec![empty_view()]);
        self.refresh();
        if !again {
            self.edit(true)
        }
    }
    pub fn next_space(&mut self, by: i64) {
        let n = self.spaces.len() as i64;
        if n > 1 {
            let at = self.spaces.iter().position(|s| s.id == self.space).map_or(-1, |p| p as i64);
            let id = self.spaces[(at + by).rem_euclid(n) as usize].id.clone();
            self.go_space(&id, false)
        }
    }
    pub fn set_spaces(&mut self, list: Vec<Space>) {
        self.spaces = if list.len() > 1 { list } else { Vec::new() };
        let told: Vec<Value> = self.spaces.iter().map(|s| json!({"id": s.id, "name": s.name})).collect();
        self.setting(json!({"op": "set_spaces", "spaces": told}));
        // (the rows that are there belong to the first one before any of them moves)
        self.spaces_changed()
    }
    pub fn new_space(&mut self, item: Option<String>) {
        self.ask_name("Name of the new space", "", Box::new(move |b, name| {
            let mut list = if b.spaces.is_empty() { vec![Space { id: "main".into(), name: "Main".into() }] } else { b.spaces.clone() };
            if list.len() >= 12 {
                return;
            }
            let id = base36(now() as u64);
            list.push(Space { id: id.clone(), name: name.chars().take(24).collect() });
            b.set_spaces(list);
            match item.and_then(|k| b.find(&k)) {
                Some(i) => b.move_to_space(&i, &id),
                None => b.go_space(&id, false),
            }
        }))
    }
    pub fn rename_space(&mut self, s: &Space) {
        let id = s.id.clone();
        self.ask_name("Name of this space", &s.name.clone(), Box::new(move |b, name| {
            let mut list = b.spaces.clone();
            list.iter_mut().filter(|o| o.id == id).for_each(|o| o.name = name.chars().take(24).collect());
            b.set_spaces(list)
        }))
    }
    /// Nothing is closed: the pages go to the space before it.
    pub fn remove_space(&mut self, id: &str) {
        let Some(at) = self.spaces.iter().position(|o| o.id == id) else { return };
        let mut rest = self.spaces.clone();
        rest.remove(at);
        let Some(to) = rest.get(at.saturating_sub(1)).map(|s| s.id.clone()) else { return };
        self.home_of.values_mut().filter(|h| **h == id).for_each(|h| *h = to.clone());
        if self.space == id {
            self.space = to
        }
        self.set_spaces(rest)
    }
    /// Pages shown together move together.
    pub fn move_to_space(&mut self, item: &Item, id: &str) {
        let group: Vec<Item> = if item.view.is_none() { vec![item.clone()] } else { self.all.iter().filter(|i| i.view == item.view).cloned().collect() };
        for i in &group {
            self.home_of.insert(i.key.clone(), id.into());
        }
        if group.iter().any(|i| i.active) {
            self.space = id.into()
        }
        self.refresh()
    }

    // ---- Pinned pages -------------------------------------------------------------------
    /// The same rows as the others, without a cross: closing one only leaves it, and it is opened again if its page disappears.
    pub fn set_pin(&mut self, item: &Item, on: bool) {
        if on { self.locked.insert(item.key.clone()); } else { self.locked.remove(&item.key); }
        // A new pin joins the others at the top.
        if on {
            let mut keys: Vec<String> = self.items.iter().map(|i| i.key.clone()).filter(|k| *k != item.key).collect();
            let last = self.items.iter().filter(|i| i.locked && i.key != item.key).count();
            keys.insert(last.min(keys.len()), item.key.clone());
            self.order_first(&keys)
        }
        self.refresh()
    }
    pub fn leave(&mut self) {
        if let Some(to) = self.current().and_then(|now| self.last_item(&now.key)) {
            self.open(&to)
        }
    }
    /// Once: a page that is still there, or that was just asked for, is not opened again (a second browser that answers in place
    /// of the first one made it come back without end).
    fn bring_back(&mut self, row: Saved) {
        if self.tabs.iter().any(|t| t.url == row.url) || now() - self.brought.get(&row.url).copied().unwrap_or(0.0) < 15000.0 {
            return;
        }
        self.brought.insert(row.url.clone(), now());
        let url = row.url.clone();
        self.waiting.push(row);
        self.clock.restart(T::UndoEnd, 5000);
        self.send(json!({"op": "create_tab", "url": url, "quiet": true}))
    }
    /// Pins of the earlier versions become ordinary pinned rows, once.
    pub fn old_pin(&mut self) {
        if !self.online || self.starting || self.old_pins.is_empty() {
            return;
        }
        let (id, url, _) = self.old_pins.remove(0);
        let host = |u: &str| super::find::web(u).map(|r| r.split(['/', '?', '#']).next().unwrap_or("").to_lowercase());
        let free = |i: &&Item| i.tab() && !i.locked;
        let there = self.all.iter().filter(free).find(|i| i.url == url).or(self.all.iter().filter(free).find(|i| host(&i.url) == host(&url))).cloned();
        match there {
            Some(i) => self.set_pin(&i, true),
            None => {
                let home = self.space.clone();
                self.bring_back(Saved { url, home, pin: true, ..Saved::default() })
            }
        }
        self.setting(json!({"op": "unpin", "pinId": id}));
        self.clock.start(T::OldPins, 1500)
    }

    // ---- Undo a close -------------------------------------------------------------------
    fn page_closed(&mut self, at: usize, i: &Item) {
        let row = Saved { url: i.url.clone(), title: i.title.clone(), home: self.home_of.get(&i.key).cloned().unwrap_or_default(), n: at as f64, pin: i.locked, ..Saved::default() };
        if i.locked {
            return self.later.push(("bring", Box::new(move |b| b.bring_back(row))));
        }
        if i.url.is_empty() || super::find::new_tab(&i.url) {
            return;
        }
        self.closed.push(row);
        let more = self.closed.len().saturating_sub(10);
        self.closed.drain(..more);
        self.clock.restart(T::ClosedEnd, 8000)
    }
    pub fn undo_close(&mut self) {
        if let Some(c) = self.closed.pop() {
            self.waiting.push(c);
            self.clock.restart(T::UndoEnd, 5000)
        }
        self.send(json!({"op": "undo_close"}))
    }

    // ---- Memory: rows, spaces and views come back after a restart --------------------------
    /// Written two seconds after the last real change; titles, which may move all the time, do not count.
    pub fn note(&mut self) {
        if self.starting || self.closing || !self.settings_loaded {
            return;
        }
        let front = self.low_front().map(|i| i.key);
        self.all.iter_mut().for_each(|i| i.front = i.low > 0.0 && Some(&i.key) == front.as_ref());
        let mut rows = logic::snapshot(&self.all, &self.home_of, &self.windows);
        if !self.online {
            rows.extend(self.waiting.iter().cloned())
        }
        let map: serde_json::Map<String, Value> = self.map.iter().map(|(k, v)| (k.to_string(), v.as_str().into())).collect();
        let text = json!({"session": self.session, "space": self.space, "active": self.last_active, "map": map, "rows": rows.iter().map(Saved::write).collect::<Vec<_>>()}).to_string();
        if text != self.pending {
            self.pending = text;
            self.clock.restart(T::Remember, 2000)
        }
    }
    fn saved(&self) -> Option<Value> {
        std::fs::read(&self.memory).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()).filter(|m| m["rows"].is_array())
    }
    pub fn keep(&self) {
        if !self.pending.is_empty() && !self.starting && !self.closing {
            super::jobs::replace(&self.memory, self.pending.as_bytes())
        }
    }
    pub fn recall_session(&mut self) {
        let Some(mut m) = self.saved() else { return };
        let rows: Vec<Saved> = m["rows"].as_array().unwrap().iter().map(Saved::read).collect();
        if rows.is_empty() {
            return;
        }
        self.space = m["space"].as_str().unwrap_or("").into();
        self.waiting = rows.clone();
        self.starting = true;
        // Same session: the bar alone was restarted. New session: the applications are opened again.
        if m["session"] == self.session.as_str() {
            self.wanted.clear();
            self.map = m["map"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_string()))).collect();
            for r in rows.iter().filter(|r| r.side.is_some_and(Side::far)) {
                if let Some(v) = r.view {
                    self.turned.insert(v, true);
                }
            }
            self.start_end(6000)
        } else {
            self.wanted = m["active"].as_str().unwrap_or("").into();
            m["session"] = self.session.as_str().into();
            super::jobs::replace(&self.memory, m.to_string().as_bytes());
            self.clock.restart(T::Reopen, 1500);
            self.start_end(30000)
        }
    }
    pub fn start_end(&mut self, ms: u64) {
        self.start_wait = ms;
        self.clock.restart(T::StartEnd, ms)
    }
    pub fn reopen(&mut self) {
        let mut done: HashSet<String> = HashSet::new();
        for r in self.waiting.clone().iter().filter(|r| r.window) {
            if ["foot", "footclient"].contains(&&*r.app) {
                self.terminal(&[]);
                continue;
            }
            let Some(a) = super::apps::lookup(&self.apps, &r.app) else { continue };
            if !(Win { class: r.app.clone(), ..Win::default() }).chrome() && done.insert(a.id.clone()) {
                self.run(&a.command)
            }
        }
    }
    /// Chrome left: its rows wait for it, from the last calm state. Restarted by us, it is back at once.
    pub fn online_changed(&mut self) {
        if !self.settings_loaded {
            return;
        }
        if self.online {
            if self.starting {
                let wait = if std::mem::take(&mut self.soon) { 4000 } else { 25000 };
                self.start_end(wait)
            }
            return;
        }
        let rows: Vec<Saved> = self.saved().map_or(Vec::new(), |m| m["rows"].as_array().unwrap().iter().map(Saved::read).filter(|r| !r.window).collect());
        if self.starting || self.closing || rows.is_empty() {
            return;
        }
        self.waiting = rows;
        self.wanted.clear();
        self.placed.clear();
        self.starting = true;
        self.clock.stop(T::StartEnd)
    }
    pub fn started(&mut self) {
        // Still without Chrome: keep its rows for later.
        if !self.online && self.waiting.iter().any(|r| !r.window) && self.start_wait != 6000 {
            return self.start_end(self.start_wait);
        }
        self.pairs = logic::joins(&self.placed);
        self.refloat = self.placed.iter().filter_map(|(k, p)| Some((k.clone(), p.hover?, p.kept))).collect();
        self.relow = self.placed.iter().filter(|p| p.1.low > 0.0).map(|(k, p)| Relow { key: k.clone(), height: p.low, wide: p.low_wide, front: p.front }).collect();
        self.relow.sort_by_key(|l| l.front);
        self.wanted = self.placed.iter().find(|p| p.1.key == self.wanted).map_or(String::new(), |p| p.0.clone());
        let lost: Vec<Saved> = std::mem::take(&mut self.waiting).into_iter().filter(|r| (r.pin || r.low > 0.0) && !r.window).collect();
        self.starting = false;
        self.refresh();
        self.clock.restart(T::Pairing, 250);
        for r in lost {
            self.bring_back(Saved { url: r.url, home: r.home, n: r.n, pin: r.pin, low: r.low, ..Saved::default() })
        }
    }
    /// Views are built one pair after the other, then the page that was active comes back.
    pub fn pairing(&mut self) {
        let again = |b: &mut Bar| b.clock.restart(T::Pairing, 250);
        if self.detaching.is_some() {
            return again(self);
        }
        while !self.pairs.is_empty() {
            match &mut self.pairs[0] {
                Join::Hold { key, side, ratio, tries } => {
                    let page = self.all.iter().find(|i| i.key == *key).cloned();
                    // (the last page has just moved in: the list may not know it yet)
                    *tries += 1;
                    if page.as_ref().is_some_and(|p| p.view.is_none()) && *tries < 8 {
                        return again(self);
                    }
                    let (side, ratio) = (*side, *ratio);
                    self.pairs.remove(0);
                    if let Some(p) = page.filter(|p| p.view.is_some()) {
                        self.settle(&p, side, (ratio > 0.0).then_some(ratio));
                        return again(self);
                    }
                }
                Join::Pair { left, right, up } => {
                    let (a, b, up) = (left.clone(), right.clone(), *up);
                    self.pairs.remove(0);
                    if let (Some(a), Some(b)) = (self.find(&a), self.find(&b)) {
                        if a.view.is_none() || a.view != b.view {
                            self.join(&a, &b, if up { Side::Up } else { Side::Left });
                            return again(self);
                        }
                    }
                }
            }
        }
        while !self.refloat.is_empty() {
            let (key, own, kept) = self.refloat.remove(0);
            if let Some(p) = self.find(&key).filter(|p| !p.hover) {
                self.float_out(&p, None, Some(own), kept);
                return again(self);
            }
        }
        while !self.relow.is_empty() {
            let l = self.relow.remove(0);
            if let Some(p) = self.find(&l.key).filter(Item::free) {
                self.low_put(&p, l.height, -1, l.wide);
                return again(self);
            }
        }
        let wanted = std::mem::take(&mut self.wanted);
        if let Some(i) = self.find(&wanted).filter(|i| !i.hover) {
            self.open(&i)
        }
    }

    // ---- Names typed in the bar -----------------------------------------------------------
    pub fn ask_name(&mut self, hint: &'static str, text: &str, done: Done) {
        if !self.expanded {
            (self.expanded, self.fold_back) = (true, true)
        }
        self.page = "";
        self.listing = false;
        self.query.clear();
        self.naming = Some(Naming { hint, done });
        self.editing = true;
        self.pages.focus_on("name", text, true)
    }
    pub fn open(&mut self, item: &Item) {
        // (these two come over a page, or beside it)
        if item.hover || item.low > 0.0 {
            self.drop_draft()
        }
        if item.hover {
            return self.show_float(item);
        }
        if item.kind == Kind::Gap {
            return self.open_gap(&item.key);
        }
        self.forget_draft();
        self.page = "";
        self.end_edit();
        // In the bar: it takes the place of the page that was shown there, and the keyboard goes to it.
        if item.low > 0.0 {
            if !self.expanded {
                self.toggle()
            }
            self.low_key = item.key.clone();
            self.low_place();
            if valid(&item.address) {
                self.dispatch(vec![focus_call(&item.address)]);
                self.expect(item)
            }
            return;
        }
        (self.filled, self.cleared) = (false, false);
        self.gap_at.clear();
        if self.spaces.len() > 1 {
            if let Some(h) = self.home_of.get(&item.key).filter(|h| !h.is_empty() && **h != self.space).cloned() {
                self.space = h;
                self.clock.restart(T::SpaceHold, 400)
            }
        }
        self.blank = false;
        // The compositor changes the view at once. Chrome is told only when its page changes, and never asks for the focus: that
        // request could arrive after a later choice.
        let there = valid(&item.address);
        if there {
            self.dispatch(vec![focus_call(&item.address)])
        }
        if item.tab() && !(item.pane && there) {
            self.send(json!({"op": "activate_tab", "id": item.id, "quick": there}))
        }
        self.expect(item);
        let away: Vec<String> = self.floats().iter().filter(|f| f.shown && !f.kept).map(|f| f.address.clone()).collect();
        away.iter().for_each(|a| self.put_away(a))
    }
    /// Mark the row now; the real state follows a moment later.
    pub fn expect(&mut self, item: &Item) {
        let Some(last) = self.win_at(&item.address).map(|w| w.focus) else { return };
        self.windows_text.clear();
        for c in &mut self.windows {
            if c.address == item.address { c.focus = 0 } else if c.focus >= 0 && c.focus < last { c.focus += 1 }
        }
        if item.tab() && !item.pane {
            self.tabs.iter_mut().filter(|t| t.window == item.window).for_each(|t| t.pane = t.id == item.id)
        }
        self.refresh()
    }
    pub fn close(&mut self, item: &Item) {
        if item.gap() {
            return self.remove_gap(&item.key);
        }
        if item.locked {
            if item.active {
                self.leave()
            }
            return;
        }
        if item.tab() && self.online {
            self.send(json!({"op": "close_tab", "id": item.id}))
        } else if valid(&item.address) {
            self.dispatch(vec![format!("hl.dsp.window.close({{{}}})", win(&item.address))])
        }
    }
    pub fn close_current(&mut self) {
        let now = self.current();
        if self.blank && !self.gap_at.is_empty() {
            let gap = self.gap_at.clone();
            return self.remove_gap(&gap);
        }
        if now.is_some_and(|i| i.locked) {
            return self.leave();
        }
        if let Some(id) = self.active_tab().map(|t| t.id).filter(|_| self.online) {
            self.send(json!({"op": "close_tab", "id": id}))
        } else if let Some(a) = self.focused().filter(|w| !w.chrome()).map(|w| w.address.clone()) {
            // Without news from Chrome its window may hold many pages: they are not closed all at once.
            self.dispatch(vec![format!("hl.dsp.window.close({{{}}})", win(&a))])
        }
    }
    /// The bar goes from the row shown now to the next one. Several quick presses continue from the last row asked for.
    pub fn step(&mut self, by: i64) {
        let from = if self.stepped.is_empty() { self.back_item().map_or(String::new(), |i| i.key) } else { self.stepped.clone() };
        let Some(next) = logic::neighbour(&self.pages(), &from, by).cloned() else { return };
        self.stepped = next.key.clone();
        self.clock.restart(T::Stepping, 400);
        self.open(&next)
    }
    pub fn shift(&mut self, by: i64) {
        if let Some(now) = self.current() {
            let keys = logic::shifted(&self.items, &now.key, by);
            self.rearrange(&now, keys)
        }
    }
    /// To the place shown by its number. An empty place is simply taken, and the old one stays empty.
    pub fn place_at(&mut self, index: usize, item: Option<Item>) {
        let Some(now) = item.or_else(|| self.current()) else { return };
        if self.items.get(index).is_none_or(Item::gap) {
            if now.view.is_none() {
                let keys = logic::swapped(&self.pad(index), &now.key, index);
                self.rearrange(&now, keys)
            }
            return;
        }
        let mut keys: Vec<String> = self.items.iter().map(|r| r.key.clone()).filter(|k| *k != now.key).collect();
        keys.insert(index.min(keys.len()), now.key.clone());
        self.rearrange(&now, keys)
    }
    pub fn rearrange(&mut self, item: &Item, keys: Vec<String>) {
        self.order_first(&keys);
        self.tell_place(item);
        self.refresh();
        self.arrange()
    }
    pub fn tell_place(&mut self, item: &Item) {
        if item.tab() {
            self.setting(json!({"op": "move_tab", "id": item.id, "index": logic::tab_index(&self.all, &self.order, item)}))
        }
    }
}
pub fn base36(mut n: u64) -> String {
    let mut out = Vec::new();
    while n > 0 || out.is_empty() {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}
