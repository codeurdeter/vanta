//! What the programs of the session say: those that play (MPRIS), those that have an icon (StatusNotifier) and its menu, and the
//! notifications, which the bar receives itself.
use super::bar::{now, Bar};
use crate::system::bus::{everything, number, text, Bus, Map, Read, Work};
use super::core::Mail;
use super::find::Player;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Mutex;
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{OwnedValue, Structure, Value};

const PLAYER: &str = "org.mpris.MediaPlayer2";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const ITEM: &str = "org.kde.StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const NOTES: &str = "org.freedesktop.Notifications";
const NOTES_PATH: &str = "/org/freedesktop/Notifications";

/// A picture given by a program: red, green, blue and what is seen of it, for each point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}
/// The icon of a program that runs without a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub raw: Option<Raw>,
    pub mark: u64,
    pub menu: String,
    pub only_menu: bool,
    pub quiet: bool,
    /// An old one (X11): its number.
    pub old: Option<u32>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub entry: String,
    pub icon: String,
    pub image: String,
    pub raw: Option<Raw>,
    pub title: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgent: bool,
    pub passing: bool,
    pub came: f64,
}
/// A line of the menu of a program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub id: i32,
    pub text: String,
    pub more: Vec<Choice>,
}

// ---- Notifications ---------------------------------------------------------------------------------
struct Notes {
    mail: Mail<Bar>,
    last: AtomicU32,
}
#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Notes {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, app_name: String, replaces_id: u32, app_icon: String, summary: String, body: String, actions: Vec<String>, hints: HashMap<String, OwnedValue>, _expire_timeout: i32) -> u32 {
        let id = if replaces_id > 0 { replaces_id } else { self.last.fetch_add(1, Ordering::Relaxed) + 1 };
        let raw = ["image-data", "image_data", "icon_data"].iter().find_map(|k| hints.get(*k)).and_then(|v| picture(v));
        let image = hints.get("image-path").or(hints.get("image_path")).map_or(String::new(), |v| text(v));
        let n = Note {
            id, app: app_name, entry: hints.text("desktop-entry"), icon: app_icon, image, raw, title: summary, body,
            actions: actions.chunks_exact(2).map(|a| (a[0].clone(), a[1].clone())).collect(),
            urgent: hints.number("urgency") == 2.0, passing: hints.yes("transient"), came: now(),
        };
        self.mail.send(move |b| b.note_came(n));
        id
    }
    fn close_notification(&self, id: u32) {
        self.mail.send(move |b| b.note_gone(id, 3));
    }
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "actions", "icon-static", "persistence"]
    }
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("vanta", "vanta", env!("CARGO_PKG_VERSION"), "1.2")
    }
}
/// (width, height, bytes in a line, has transparency, bits, channels, data)
fn picture(v: &Value) -> Option<Raw> {
    let s: &Structure = v.downcast_ref().ok()?;
    let [w, h, line, _, bits, parts, data] = s.fields() else { return None };
    let n = |v: &Value| number(v).map(|n| n as usize);
    let (w, h, line, bits, parts) = (n(w)?, n(h)?, n(line)?, n(bits)?, n(parts)?);
    let data: Vec<u8> = data.try_clone().ok()?.try_into().ok()?;
    if w == 0 || h == 0 || w > 2048 || h > 2048 || bits != 8 || !(3..=4).contains(&parts) || line < w * parts || data.len() < line * (h - 1) + w * parts {
        return None;
    }
    let out = (0..h).flat_map(|y| data[y * line..].chunks_exact(parts).take(w)).flat_map(|p| [p[0], p[1], p[2], if parts == 4 { p[3] } else { 255 }]).collect();
    Some(Raw { w: w as i32, h: h as i32, data: out })
}

// ---- Icons of programs ---------------------------------------------------------------------------------
struct Watcher {
    items: std::sync::Arc<Mutex<Vec<String>>>,
    fresh: std::sync::mpsc::Sender<String>,
    bus: Bus,
}
#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String, #[zbus(header)] h: zbus::message::Header<'_>) {
        let from = h.sender().map_or(String::new(), |s| s.to_string());
        let item = if service.starts_with('/') { format!("{from}{service}") } else { format!("{service}/StatusNotifierItem") };
        let mut all = self.items.lock().unwrap();
        if !all.contains(&item) {
            all.push(item.clone())
        }
        let _ = self.fresh.send(item);
        // (whoever reads them sleeps until something is said)
        self.bus.ask(|_| {})
    }
    fn register_status_notifier_host(&self, _service: String) {}
    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.lock().unwrap().clone()
    }
    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}
/// The smallest picture that is large enough; its points come as alpha, red, green, blue.
fn pixmap(v: Option<&OwnedValue>) -> Option<Raw> {
    let all: Vec<(i32, i32, Vec<u8>)> = v?.try_clone().ok()?.try_into().ok()?;
    let good = |p: &&(i32, i32, Vec<u8>)| p.0 > 0 && p.1 > 0 && p.0 <= 1024 && p.1 <= 1024 && p.2.len() == (p.0 * p.1 * 4) as usize;
    let one = all.iter().filter(good).min_by_key(|p| if p.0 >= 24 { p.0 } else { 10_000 - p.0 })?;
    Some(Raw { w: one.0, h: one.1, data: one.2.chunks_exact(4).flat_map(|p| [p[1], p[2], p[3], p[0]]).collect() })
}
fn entry(c: &Connection, item: &str) -> Option<Entry> {
    let (bus, path) = item.split_at(item.find('/')?);
    let m = everything(c, bus, path, ITEM)?;
    let (id, title) = (m.text("Id"), m.text("Title"));
    let urgent = m.text("Status") == "NeedsAttention" && !(m.text("AttentionIconName").is_empty() && m.get("AttentionIconPixmap").is_none());
    let k = |s: &str| if urgent { format!("Attention{s}") } else { s.to_string() };
    let mut icon = m.text(&k("IconName"));
    // (a folder of its own for its icons)
    let own = m.text("IconThemePath");
    if !own.is_empty() && !icon.is_empty() && !icon.starts_with('/') {
        icon = ["png", "svg"].iter().map(|e| format!("{own}/{icon}.{e}")).find(|f| std::path::Path::new(f).is_file()).unwrap_or(icon)
    }
    let raw = pixmap(m.get(&*k("IconPixmap")));
    let mark = raw.as_ref().map_or(0, |r| { use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); r.data.hash(&mut h); h.finish() });
    Some(Entry { key: item.into(), name: format!("{id} {title}"), icon, raw, mark, menu: m.text("Menu"), only_menu: m.yes("ItemIsMenu"), quiet: m.text("Status") == "Passive", old: None })
}
/// (number, what it says, its own lines), read as far as it goes.
fn choice(v: &Value) -> Option<Choice> {
    let s: &Structure = match v { Value::Value(v) => return choice(v), Value::Structure(s) => s, _ => return None };
    let [id, props, more] = s.fields() else { return None };
    let props: HashMap<String, OwnedValue> = props.try_clone().ok()?.try_into().ok()?;
    let no = |k: &str| props.get(k).is_some_and(|v| bool::try_from(v.try_clone().unwrap_or(false.into())).ok() == Some(false));
    let Value::Array(more) = more else { return None };
    let label = props.text("label");
    // One line under a letter marks its key; two are a line that is written.
    let mut text = String::new();
    let mut rest = label.chars().peekable();
    while let Some(c) = rest.next() {
        if c != '_' { text.push(c) } else if rest.peek() == Some(&'_') { text.push('_'); rest.next(); }
    }
    if props.number("toggle-state") == 1.0 {
        text = format!("\u{2713} {text}")
    }
    let root = number(id)? as i32 == 0;
    if !root && (no("visible") || no("enabled") || props.text("type") == "separator" || text.is_empty()) {
        return None;
    }
    Some(Choice { id: number(id)? as i32, text, more: more.iter().filter_map(choice).collect() })
}

// ---- Programs that play --------------------------------------------------------------------------------
fn player(c: &Connection, bus: &str) -> Option<Player> {
    let (own, now_) = (everything(c, bus, PLAYER_PATH, PLAYER)?, everything(c, bus, PLAYER_PATH, &format!("{PLAYER}.Player"))?);
    let about: Map = now_.get("Metadata").and_then(|m| m.try_clone().ok()).and_then(|m| m.try_into().ok()).unwrap_or_default();
    let seconds = |v: f64| v / 1e6;
    let length = seconds(about.number("mpris:length"));
    let (play, pause) = (now_.yes("CanPlay"), now_.yes("CanPause"));
    let control = now_.get("CanControl").is_none() || now_.yes("CanControl");
    Some(Player {
        bus: bus.into(), identity: own.text("Identity"), entry: own.text("DesktopEntry"), title: about.text("xesam:title"), playing: now_.text("PlaybackStatus") == "Playing", control,
        next: control && now_.yes("CanGoNext"), previous: control && now_.yes("CanGoPrevious"), toggle: control && (play || pause), seek: control && now_.yes("CanSeek"),
        volume: now_.get("Volume").and_then(|v| number(v)), length: if now_.contains_key("Position") && length < 360_000.0 { length.max(0.0) } else { 0.0 }, position: seconds(now_.number("Position")),
        at: now(), rate: match now_.number("Rate") { r if r > 0.0 => r, _ => 1.0 }, track: about.text("mpris:trackid"),
    })
}

/// Everything of the session bus, in one thread.
pub fn open(mail: &Mail<Bar>) -> Bus {
    let (bus, line) = Bus::new();
    let (own, mail) = (bus.clone(), mail.clone());
    let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || if let Err(e) = work(&own, line, &mail) { eprintln!("session: {e}") });
    bus
}
fn work(bus: &Bus, line: Receiver<Work>, mail: &Mail<Bar>) -> zbus::Result<()> {
    let items = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (fresh, came) = std::sync::mpsc::channel();
    let build = Builder::session().and_then(|b| b.serve_at(NOTES_PATH, Notes { mail: mail.clone(), last: 0.into() })).and_then(|b| b.serve_at(WATCHER_PATH, Watcher { items: items.clone(), fresh, bus: bus.clone() }));
    let item_rule = format!("type='signal',interface='{ITEM}'");
    let c = bus.listen(build, &["type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged'", "type='signal',path='/org/mpris/MediaPlayer2'", &item_rule])?;
    // The one that is there already keeps its place; when it goes, the bar takes it.
    let ask = |name: &str| c.request_name_with_flags(name, zbus::fdo::RequestNameFlags::AllowReplacement.into()).is_ok_and(|r| matches!(r, zbus::fdo::RequestNameReply::PrimaryOwner | zbus::fdo::RequestNameReply::AlreadyOwner));
    ask(NOTES);
    let watching = ask(WATCHER);
    let dbus = |word: &str, with: &str| c.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), word, &with);
    let owner = |name: &str| dbus("GetNameOwner", name).ok().and_then(|m| m.body().deserialize::<String>().ok()).unwrap_or_default();
    // Programs that were there before the bar.
    let mut players: HashMap<String, String> = HashMap::new();
    let mut owners: HashMap<String, String> = HashMap::new();
    let names: Vec<String> = c.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &())?.body().deserialize()?;
    let tell_player = |name: &str| { let p = player(&c, name); let name = name.to_string(); mail.send(move |b| b.player_told(&name, p)); };
    let tell_item = |item: &str| { let e = entry(&c, item); let item = item.to_string(); mail.send(move |b| b.entry_told(&item, e)); };
    for n in names.iter().filter(|n| n.starts_with(&format!("{PLAYER}."))) {
        players.insert(owner(n), n.clone());
        tell_player(n)
    }
    let add = |item: String, owners: &mut HashMap<String, String>| {
        let name = item.split('/').next().unwrap_or("").to_string();
        owners.insert(item.clone(), if name.starts_with(':') { name } else { owner(&name) });
        tell_item(&item)
    };
    if watching {
        // Those of before have to be told that somebody listens: they announce themselves when the name comes.
        let _ = c.emit_signal(None::<&str>, WATCHER_PATH, WATCHER, "StatusNotifierHostRegistered", &());
    } else if let Some(all) = everything(&c, WATCHER, WATCHER_PATH, WATCHER).and_then(|m| m.get("RegisteredStatusNotifierItems").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())) {
        all.into_iter().for_each(|i| add(i, &mut owners))
    }
    for w in line {
        came.try_iter().for_each(|i| add(i, &mut owners));
        let m = match w {
            Work::Do(f) => {
                f(&c);
                continue;
            }
            Work::News(m) => m,
        };
        let h = m.header();
        let (from, face, member) = (h.sender().map_or("", |s| s.as_str()).to_string(), h.interface().map_or("", |i| i.as_str()).to_string(), h.member().map_or("", |i| i.as_str()).to_string());
        if member == "NameOwnerChanged" {
            let Ok((name, old, new)) = m.body().deserialize::<(String, String, String)>() else { continue };
            if name.starts_with(&format!("{PLAYER}.")) {
                players.remove(&old);
                if new.is_empty() {
                    mail.send(move |b| b.player_told(&name, None));
                } else {
                    players.insert(new, name.clone());
                    tell_player(&name)
                }
            } else if new.is_empty() {
                let gone: Vec<String> = owners.iter().filter(|(_, o)| **o == name || **o == old).map(|(i, _)| i.clone()).collect();
                for i in gone {
                    owners.remove(&i);
                    items.lock().unwrap().retain(|o| *o != i);
                    mail.send(move |b| b.entry_told(&i, None));
                }
            }
        } else if face == ITEM {
            let path = h.path().map_or(String::new(), |p| p.to_string());
            let item = owners.iter().find(|(i, o)| **o == from && i.ends_with(&path)).map(|(i, _)| i.clone());
            if let Some(i) = item { tell_item(&i) }
        } else if let Some(name) = players.get(&from) {
            tell_player(name)
        }
    }
    Ok(())
}

impl Bar {
    fn player_told(&mut self, name: &str, p: Option<Player>) {
        let at = self.players.iter().position(|o| o.bus == name);
        match (at, p) {
            (Some(n), Some(p)) => self.players[n] = p,
            (None, Some(p)) => self.players.push(p),
            (Some(n), None) => drop(self.players.remove(n)),
            _ => return,
        }
        self.refresh()
    }
    fn entry_told(&mut self, item: &str, e: Option<Entry>) {
        self.entries.retain(|o| o.key != item);
        self.entries.extend(e)
    }
    pub fn play(&mut self, p: &Player, word: &'static str) {
        self.session_bus.call(&p.bus, PLAYER_PATH, "org.mpris.MediaPlayer2.Player", word, ());
        if word == "PlayPause" {
            if let Some(o) = self.players.iter_mut().find(|o| o.bus == p.bus) {
                let at = now();
                if o.playing { o.position += (at - o.at) / 1000.0 * o.rate }
                (o.playing, o.at) = (!o.playing, at)
            }
            self.refresh()
        }
    }
    pub fn play_at(&mut self, p: &Player, place: f64) {
        if let Some(o) = self.players.iter_mut().find(|o| o.bus == p.bus) {
            (o.position, o.at) = (place, now())
        }
        let (by, name, track) = (((place - (p.position + if p.playing { (now() - p.at) / 1000.0 * p.rate } else { 0.0 })) * 1e6) as i64, p.bus.clone(), p.track.clone());
        self.session_bus.ask(move |c| {
            let face = Some("org.mpris.MediaPlayer2.Player");
            let _ = match zbus::zvariant::ObjectPath::try_from(track.as_str()) {
                Ok(t) => c.call_method(Some(&*name), PLAYER_PATH, face, "SetPosition", &(t, (place * 1e6) as i64)),
                _ => c.call_method(Some(&*name), PLAYER_PATH, face, "Seek", &by),
            };
        });
        self.refresh()
    }
    pub fn play_loud(&mut self, p: &Player, volume: f64) {
        if let Some(o) = self.players.iter_mut().find(|o| o.bus == p.bus) {
            o.volume = Some(volume)
        }
        self.session_bus.set(&p.bus, PLAYER_PATH, "org.mpris.MediaPlayer2.Player", "Volume", volume);
        self.refresh()
    }
    /// 1 left, 2 middle, 3 right.
    pub fn entry_press(&mut self, e: &Entry, button: u8, x: f64, y: f64) {
        let Some((name, path)) = e.key.find('/').map(|n| e.key.split_at(n)) else { return };
        let at = (x as i32, y as i32);
        match button {
            2 => self.session_bus.call(name, path, ITEM, "SecondaryActivate", at),
            1 if !e.only_menu => self.session_bus.call(name, path, ITEM, "Activate", at),
            _ if !e.menu.is_empty() => {
                let (bus, menu, mail) = (name.to_string(), e.menu.clone(), self.mail.clone());
                self.session_bus.ask(move |c| {
                    let face = Some("com.canonical.dbusmenu");
                    let _ = c.call_method(Some(&*bus), &*menu, face, "AboutToShow", &0i32);
                    let said = c.call_method(Some(&*bus), &*menu, face, "GetLayout", &(0i32, -1i32, Vec::<String>::new()));
                    let all: Vec<OwnedValue> = said.ok().and_then(|m| m.body().deserialize::<(u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>))>().ok()).map_or(Vec::new(), |r| r.1.2);
                    let all: Vec<Choice> = all.iter().filter_map(|v| choice(v)).collect();
                    if !all.is_empty() {
                        mail.send(move |b| b.entry_menu(bus, menu, all, y));
                    }
                })
            }
            _ => self.session_bus.call(name, path, ITEM, "ContextMenu", at),
        }
    }
    fn entry_menu(&mut self, bus: String, menu: String, all: Vec<Choice>, y: f64) {
        let lines = all.into_iter().map(|c| {
            let (bus, menu) = (bus.clone(), menu.clone());
            let text = c.text.clone();
            let act: super::view::Do = std::rc::Rc::new(move |b: &mut Bar| {
                if !c.more.is_empty() {
                    return b.entry_menu(bus.clone(), menu.clone(), c.more.clone(), y);
                }
                let at = (now() / 1000.0) as u32;
                let nothing: OwnedValue = 0i32.into();
                b.session_bus.call(&bus, &menu, "com.canonical.dbusmenu", "Event", (c.id, "clicked".to_string(), nothing, at))
            });
            (text, act)
        }).collect();
        self.menu = Some(super::view::Menu { y, lines })
    }
    // ---- Notifications: shown in the bar for a moment, then kept behind the bell ----------
    fn note_came(&mut self, n: Note) {
        let (id, urgent) = (n.id, n.urgent);
        match self.notes.iter_mut().find(|o| o.id == id) {
            Some(o) => *o = n,
            None => self.notes.push(n),
        }
        if !self.quiet || urgent {
            self.fresh.retain(|f| *f != id);
            self.fresh.push(id);
            if !urgent {
                self.clock.restart(super::bar::T::NoteLife(id), 8000)
            }
        }
        if self.notes.len() > 60 {
            let old = self.notes[0].id;
            self.note_gone(old, 1)
        }
    }
    /// why: 1 it expired, 2 removed here, 3 by its program.
    pub fn note_gone(&mut self, id: u32, why: u32) {
        let was = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.fresh.retain(|f| *f != id);
        self.clock.stop(super::bar::T::NoteLife(id));
        if self.notes.len() < was {
            self.session_bus.ask(move |c| drop(c.emit_signal(None::<&str>, NOTES_PATH, NOTES, "NotificationClosed", &(id, why))))
        }
    }
    /// It becomes a single line. The pointer holds it: it waits again once that is gone (`run.rs`).
    pub fn settle_note(&mut self, id: u32) {
        if self.over.names.contains(&("note", id as u64)) {
            return;
        }
        self.fresh.retain(|f| *f != id);
        if self.notes.iter().any(|n| n.id == id && n.passing) {
            self.note_gone(id, 1)
        }
    }
    pub fn note_act(&mut self, id: u32, action: &str) {
        let action = action.to_string();
        self.session_bus.ask(move |c| drop(c.emit_signal(None::<&str>, NOTES_PATH, NOTES, "ActionInvoked", &(id, action))));
        self.note_gone(id, 2)
    }
    pub fn open_note(&mut self, id: u32) {
        let Some(n) = self.notes.iter().find(|n| n.id == id).cloned() else { return };
        let main = n.actions.iter().any(|a| a.0 == "default");
        let name = if n.entry.is_empty() { &n.app } else { &n.entry }.to_lowercase();
        let window = self.windows.iter().find(|w| w.class.to_lowercase() == name).map(|w| w.address.clone());
        if self.page == "notes" {
            self.leave_page()
        }
        if let Some(a) = window.filter(|_| !main) {
            self.dispatch(vec![super::bar::focus_call(&a)])
        }
        if main { self.note_act(id, "default") } else { self.note_gone(id, 2) }
    }
}
