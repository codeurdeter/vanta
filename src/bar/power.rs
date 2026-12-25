//! The system bus: the battery and how fast the computer goes, Bluetooth, the Wi-Fi.
use super::bar::Bar;
use crate::system::blue::{self, Event as BlueEvent};
use crate::system::bus::{everything, Bus, Map, Read, Work};
use super::core::Mail;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const UPOWER: &str = "org.freedesktop.UPower";
const MODES: (&str, &str) = ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles");
const BLUEZ: &str = "org.bluez";
const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub there: bool,
    /// From 0 to 100.
    pub percent: f64,
    pub charging: bool,
    pub unplugged: bool,
    pub to_empty: f64,
    pub to_full: f64,
    // The battery itself.
    pub folder: String,
    pub energy: f64,
    pub whole: f64,
    pub rate: f64,
    pub health: f64,
    pub mode: String,
    pub modes: Vec<String>,
}
impl Battery {
    pub fn charge(&self) -> i64 {
        self.percent.round() as i64
    }
    /// "charging", "held" (plugged in, nothing left to charge) or "battery".
    pub fn state(&self, charging: bool) -> &'static str {
        if self.unplugged { "battery" } else if charging { "charging" } else { "held" }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub path: String,
    pub address: String,
    pub name: String,
    pub kind: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blue {
    pub adapter: String,
    pub on: bool,
    pub searching: bool,
    pub devices: Vec<Device>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lock {
    #[default]
    Open,
    Password,
    /// A company or a school: more than a password.
    Other,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub name: String,
    pub strength: f64,
    pub lock: Lock,
    pub point: String,
    pub saved: String,
    pub connected: bool,
    pub joining: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wifi {
    pub card: String,
    pub on: bool,
    pub allowed: bool,
    pub live: String,
    pub list: Vec<Network>,
}

pub fn open(mail: &Mail<Bar>) -> Bus {
    let (bus, line) = Bus::new();
    let state = blue::Shared::default();
    let shared = state.clone();
    mail.send(move |bar| bar.pages.blue_agent = shared);
    let (own, mail) = (bus.clone(), mail.clone());
    let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || if let Err(e) = work(&own, line, &mail, state) { eprintln!("system: {e}") });
    bus
}
fn work(bus: &Bus, line: Receiver<Work>, mail: &Mail<Bar>, blue_state: blue::Shared) -> zbus::Result<()> {
    let to_bar = mail.clone();
    let notify: blue::Notify = Arc::new(move |ev| {
        to_bar.send(move |bar| bar.blue_event(ev));
    });
    let build = Builder::system().and_then(|b| b.serve_at(blue::AGENT_PATH, blue::Agent { state: blue_state.clone(), notify }));
    let c = bus.listen(build, &[
        "type='signal',sender='org.freedesktop.UPower',interface='org.freedesktop.DBus.Properties'",
        "type='signal',path='/org/freedesktop/UPower/PowerProfiles',interface='org.freedesktop.DBus.Properties'",
        "type='signal',sender='org.bluez'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.bluez'",
    ])?;
    blue::register(&c, &blue_state);
    let tell = || { let b = battery(&c); mail.send(move |bar| bar.battery_told(b)) };
    if !tell() {
        return Ok(());
    }
    let mut line = line.into_iter().peekable();
    while let Some(w) = line.next() {
        match w {
            Work::Do(f) => f(&c),
            // Several pieces of news in a row make one reading.
            Work::News(first) => {
                std::thread::sleep(std::time::Duration::from_millis(25));
                let (mut power_news, mut blue_news, mut blue_owner) = (false, false, false);
                let mut inspect = |m: &zbus::Message| {
                    let h = m.header();
                    let path = h.path().map_or("", |p| p.as_str());
                    if h.member().is_some_and(|m| m.as_str() == "NameOwnerChanged") {
                        blue_owner = true;
                        blue_news = true;
                    } else if path.starts_with("/org/bluez") {
                        blue_news = true;
                    } else {
                        power_news = true;
                    }
                };
                inspect(&first);
                while matches!(line.peek(), Some(Work::News(_))) {
                    if let Some(Work::News(m)) = line.next() {
                        inspect(&m);
                    }
                }
                if blue_owner {
                    blue::register(&c, &blue_state);
                }
                if blue_news && !mail.send(|bar| if bar.page == "bluetooth" { bar.blue_read() }) {
                    break;
                }
                if power_news && !tell() {
                    break;
                }
            }
        }
    }
    Ok(())
}
fn battery(c: &Connection) -> Battery {
    let shown = everything(c, UPOWER, "/org/freedesktop/UPower/devices/DisplayDevice", "org.freedesktop.UPower.Device").unwrap_or_default();
    let all: Vec<OwnedObjectPath> = c.call_method(Some(UPOWER), "/org/freedesktop/UPower", Some(UPOWER), "EnumerateDevices", &()).ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
    let own = all.iter().filter_map(|p| everything(c, UPOWER, p.as_str(), "org.freedesktop.UPower.Device")).find(|m| m.number("Type") == 2.0 && m.yes("PowerSupply")).unwrap_or_default();
    let modes = everything(c, MODES.0, MODES.1, MODES.0).unwrap_or_default();
    let names = modes.get("Profiles").and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<Map>::try_from(v).ok()).unwrap_or_default().iter().map(|m| m.text("Profile")).collect();
    Battery {
        there: shown.yes("IsPresent") && shown.number("Type") == 2.0,
        percent: shown.number("Percentage"), charging: shown.number("State") == 1.0,
        unplugged: everything(c, UPOWER, "/org/freedesktop/UPower", UPOWER).is_some_and(|m| m.yes("OnBattery")),
        to_empty: shown.number("TimeToEmpty"), to_full: shown.number("TimeToFull"),
        folder: own.text("NativePath"), energy: own.number("Energy"), whole: own.number("EnergyFull"), rate: own.number("EnergyRate"), health: own.number("Capacity"),
        mode: modes.text("ActiveProfile"), modes: names,
    }
}
type Objects = HashMap<OwnedObjectPath, HashMap<String, Map>>;
fn objects(c: &Connection, to: &str, path: &str) -> Option<Objects> {
    c.call_method(Some(to), path, Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &()).ok()?.body().deserialize().ok()
}
fn blue(c: &Connection) -> Blue {
    let all = objects(c, BLUEZ, "/").unwrap_or_default();
    let Some((path, own)) = all.iter().filter_map(|(p, f)| Some((p.to_string(), f.get("org.bluez.Adapter1")?))).min_by(|a, b| a.0.cmp(&b.0)) else { return Blue::default() };
    // Devices that never gave a name are beacons and neighbours: not worth a row.
    let nameless = |n: &str| n.is_empty() || n.split(['-', ':']).take(5).all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut devices: Vec<Device> = all.iter().filter_map(|(p, f)| {
        let d = f.get("org.bluez.Device1").filter(|d| d.text("Adapter") == path)?;
        let paired = d.yes("Paired");
        (paired || !nameless(&d.text("Name"))).then(|| Device { path: p.to_string(), address: d.text("Address"), name: d.text("Alias"), kind: d.text("Icon"), paired, connected: d.yes("Connected"), battery: f.get("org.bluez.Battery1").map(|b| b.number("Percentage") as i64) })
    }).collect();
    let on = own.yes("Powered");
    if on {
        blue::ensure_ready(c, &path, own);
    }
    devices.sort_by(|a, b| (b.connected, b.paired).cmp(&(a.connected, a.paired)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Blue { adapter: path, on, searching: own.yes("Discovering"), devices: if on { devices } else { Vec::new() } }
}
fn ssid(v: Option<&OwnedValue>) -> String {
    v.and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<u8>::try_from(v).ok()).map_or(String::new(), |b| String::from_utf8_lossy(&b).into_owned())
}
fn wifi(c: &Connection) -> Wifi {
    let all = objects(c, NM, "/org/freedesktop").unwrap_or_default();
    let get = |path: &str, face: &str| all.iter().find(|(p, _)| p.as_str() == path).and_then(|(_, f)| f.get(&format!("{NM}{face}")));
    let Some(root) = get(NM_PATH, "") else { return Wifi::default() };
    let Some((card, _)) = all.iter().find(|(_, f)| f.contains_key(&format!("{NM}.Device.Wireless")) && f.get(&format!("{NM}.Device")).is_none_or(|d| d.text("Interface") != crate::system::wifi::HOTSPOT)) else { return Wifi::default() };
    let card = card.to_string();
    let device = get(&card, ".Device");
    let live = device.map_or(String::new(), |d| d.text("ActiveConnection"));
    let busy = device.is_some_and(|d| (40.0..100.0).contains(&d.number("State")));
    let on = root.yes("WirelessEnabled");
    let mut out = Wifi { on, allowed: root.yes("WirelessHardwareEnabled"), live: live.clone(), list: Vec::new(), card: card.clone() };
    if !on {
        return out;
    }
    // What is saved, by the name of the network.
    let saved: Vec<OwnedObjectPath> = c.call_method(Some(NM), "/org/freedesktop/NetworkManager/Settings", Some("org.freedesktop.NetworkManager.Settings"), "ListConnections", &()).ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default();
    let mut known: HashMap<String, String> = HashMap::new();
    for s in saved {
        let told: Option<HashMap<String, Map>> = c.call_method(Some(NM), s.as_str(), Some("org.freedesktop.NetworkManager.Settings.Connection"), "GetSettings", &()).ok().and_then(|m| m.body().deserialize().ok());
        let name = told.and_then(|t| Some(ssid(t.get("802-11-wireless")?.get("ssid")))).unwrap_or_default();
        if !name.is_empty() {
            known.entry(name).or_insert(s.to_string());
        }
    }
    let now = get(&live, ".Connection.Active").map(|a| a.text("SpecificObject")).unwrap_or_default();
    let points = get(&card, ".Device.Wireless").and_then(|w| w.get("AccessPoints")).and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<OwnedObjectPath>::try_from(v).ok()).unwrap_or_default();
    for p in points {
        let Some(a) = get(p.as_str(), ".AccessPoint") else { continue };
        let name = ssid(a.get("Ssid"));
        if name.is_empty() {
            continue;
        }
        let keys = a.number("RsnFlags") as u32 | a.number("WpaFlags") as u32;
        // 0x100 a password, 0x400 one of WPA3, 0x800 protected but open to all, 0x200 a company.
        let lock = if keys & 0x500 != 0 { Lock::Password } else if keys & 0x200 != 0 || keys == 0 && a.number("Flags") as u32 & 1 != 0 { Lock::Other } else { Lock::Open };
        let here = p.as_str() == now;
        let one = Network { strength: a.number("Strength") / 100.0, lock, point: p.to_string(), saved: known.get(&name).cloned().unwrap_or_default(), connected: here && !busy, joining: here && busy, name };
        match out.list.iter_mut().find(|n| n.name == one.name) {
            Some(n) => {
                let (connected, joining) = (n.connected || one.connected, n.joining || one.joining);
                if one.strength > n.strength { *n = one }
                (n.connected, n.joining) = (connected, joining)
            }
            None => out.list.push(one),
        }
    }
    // Coarse steps of strength, so that rows do not move under the pointer.
    let step = |n: &Network| (n.strength * 3.0).round() as i64;
    out.list.sort_by(|a, b| (b.connected, !b.saved.is_empty(), step(b)).cmp(&(a.connected, !a.saved.is_empty(), step(a))).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

impl Bar {
    fn battery_told(&mut self, b: Battery) {
        if b != self.battery {
            self.battery = b
        }
    }
    pub fn set_mode(&mut self, mode: &str) {
        self.battery.mode = mode.into();
        self.system_bus.set(MODES.0, MODES.1, MODES.0, "ActiveProfile", mode.to_string())
    }
    // ---- Bluetooth: one click connects, disconnects or pairs
    pub fn blue_read(&mut self) {
        let mail = self.mail.clone();
        self.system_bus.ask(move |c| { let b = blue(c); mail.send(move |s| if s.page == "bluetooth" { s.blue_told(b) }); })
    }
    fn blue_told(&mut self, b: Blue) {
        {
            let mut s = self.pages.blue_agent.lock().unwrap();
            s.open = self.page == "bluetooth";
            s.paired = b.devices.iter().filter(|d| d.paired).map(|d| d.path.clone()).collect();
        }
        if b.on && !b.searching && !self.pages.looking && self.pages.pairing.is_empty() {
            self.system_bus.call(BLUEZ, &b.adapter, "org.bluez.Adapter1", "StartDiscovery", ());
            self.blue_read()
        }
        if self.pages.pairing.is_empty() {
            self.pages.looking = b.on;
        }
        self.pages.blue = b
    }
    pub fn blue_quiet(&mut self) {
        {
            let mut s = self.pages.blue_agent.lock().unwrap();
            s.open = false;
            if s.target.is_empty() {
                s.pending = None;
            }
        }
        self.pages.blue_confirm = None;
        if self.pages.pairing.is_empty() {
            self.pages.blue_say = (String::new(), String::new());
            self.pages.blue_code_for.clear();
        }
        let b = std::mem::take(&mut self.pages.blue);
        self.pages.looking = false;
        if b.on {
            self.system_bus.ask(move |c| drop(c.call_method(Some(BLUEZ), &*b.adapter, Some("org.bluez.Adapter1"), "StopDiscovery", &())))
        }
    }
    pub fn blue_power(&mut self, on: bool) {
        self.pages.blue.on = on;
        let path = self.pages.blue.adapter.clone();
        self.system_bus.set(BLUEZ, &path, "org.bluez.Adapter1", "Powered", on);
        if on {
            self.system_bus.set(BLUEZ, &path, "org.bluez.Adapter1", "Pairable", true);
            self.system_bus.set(BLUEZ, &path, "org.bluez.Adapter1", "Connectable", true);
            self.pages.looking = false;
            self.blue_read();
        }
    }
    pub fn blue_event(&mut self, ev: BlueEvent) {
        match ev {
            BlueEvent::Step(seq, step) => if self.pages.blue_seq == seq {
                self.pages.blue_step = step;
                self.pages.blue_say = (String::new(), String::new());
            },
            BlueEvent::Say(path, text) => {
                self.pages.blue_say = (path, text);
            }
            BlueEvent::Confirm(path, code) => {
                self.pages.blue_confirm = Some((path, code));
            }
            BlueEvent::AskCode(path, digits) => {
                self.pages.blue_code_for = path;
                self.pages.blue_digits = digits;
                self.pages.focus_on("blue_code", "", false);
                self.editing = true;
            }
            BlueEvent::Clear => {
                self.pages.blue_say = (String::new(), String::new());
                self.pages.blue_confirm = None;
                if !self.pages.blue_code_for.is_empty() {
                    self.pages.blue_code_for.clear();
                    if self.pages.active == Some("blue_code") {
                        self.typing_end();
                    }
                }
            }
        }
    }
    pub fn blue_code_submit(&mut self, code: String) {
        self.pages.blue_code_for.clear();
        blue::answer(&self.pages.blue_agent, code);
    }
    pub fn blue_code_cancel(&mut self) {
        self.pages.blue_code_for.clear();
        blue::cancel_prompt(&self.pages.blue_agent);
    }
    pub fn blue_pick(&mut self, d: &Device) {
        self.pages.problem.clear();
        if self.pages.blue_confirm.as_ref().is_some_and(|(p, _)| p == &d.path) {
            self.pages.blue_confirm = None;
            blue::answer(&self.pages.blue_agent, "ok".into());
            return;
        }
        // Clicking the busy device again cancels the attempt instead of blocking for half a minute.
        if self.pages.pairing == d.address {
            let old = std::mem::take(&mut self.pages.pairing_path);
            self.pages.pairing.clear();
            self.pages.blue_step = "";
            self.pages.blue_seq = self.pages.blue_seq.wrapping_add(1);
            self.blue_event(BlueEvent::Clear);
            {
                let mut s = self.pages.blue_agent.lock().unwrap();
                s.target.clear();
                s.pending = None;
            }
            blue::cancel_device(old);
            self.pages.looking = false;
            self.blue_read();
            return;
        }
        if !self.pages.pairing_path.is_empty() {
            blue::cancel_device(std::mem::take(&mut self.pages.pairing_path));
        }
        self.blue_event(BlueEvent::Clear);
        self.pages.blue_seq = self.pages.blue_seq.wrapping_add(1);
        let seq = self.pages.blue_seq;
        self.pages.pairing = d.address.clone();
        self.pages.pairing_path = d.path.clone();
        self.pages.blue_step = if d.connected { "disconnecting…" } else if d.paired { "connecting…" } else { "pairing…" };
        if d.paired {
            self.pages.looking = false;
        }
        let (adapter, path, kind, paired, connected) = (self.pages.blue.adapter.clone(), d.path.clone(), d.kind.clone(), d.paired, d.connected);
        let (state, bus, to_bar) = (self.pages.blue_agent.clone(), self.system_bus.clone(), self.mail.clone());
        let notify: blue::Notify = Arc::new(move |ev| {
            to_bar.send(move |bar| bar.blue_event(ev));
        });
        self.mail.job(
            move || blue::act(&adapter, &path, &kind, paired, connected, &state, &bus, &notify, seq),
            move |s: &mut Bar, err| {
                if s.pages.blue_seq != seq {
                    return;
                }
                s.pages.pairing.clear();
                s.pages.pairing_path.clear();
                s.pages.blue_step = "";
                s.blue_event(BlueEvent::Clear);
                s.pages.problem = err;
                if s.page == "bluetooth" {
                    s.pages.looking = false;
                    s.blue_read();
                }
            },
        )
    }
    pub fn blue_forget(&mut self, d: &Device) {
        if let Ok(p) = OwnedObjectPath::try_from(d.path.clone()) {
            self.pages.blue_agent.lock().unwrap().paired.remove(&d.path);
            let own = self.pages.blue.adapter.clone();
            self.system_bus.call(BLUEZ, &own, "org.bluez.Adapter1", "RemoveDevice", p);
            self.pages.looking = false;
            self.blue_read();
        }
    }
    // ---- Wi-Fi: one click joins a known or open network, a protected one asks for its password
    pub fn wifi_read(&mut self, look: bool) {
        let mail = self.mail.clone();
        self.system_bus.ask(move |c| {
            let w = wifi(c);
            if look && w.on {
                let _ = c.call_method(Some(NM), &*w.card, Some("org.freedesktop.NetworkManager.Device.Wireless"), "RequestScan", &HashMap::<String, OwnedValue>::new());
            }
            mail.send(move |s| if s.page == "wifi" { s.pages.wifi = w });
        })
    }
    pub fn wifi_power(&mut self, on: bool) {
        self.pages.wifi.on = on;
        self.system_bus.set(NM, NM_PATH, NM, "WirelessEnabled", on)
    }
    pub fn wifi_pick(&mut self, n: &Network) {
        self.pages.problem.clear();
        if n.connected || n.joining {
            return;
        }
        if n.saved.is_empty() && n.lock != Lock::Open {
            if n.lock == Lock::Other {
                return self.wifi_advanced();
            }
            self.pages.asking = if self.pages.asking == n.name { String::new() } else { n.name.clone() };
            if self.pages.asking.is_empty() { self.end_edit() } else { self.pages.focus_on("password", "", false) }
            return;
        }
        self.pages.asking.clear();
        let path = |p: &str| OwnedObjectPath::try_from(if p.is_empty() { "/" } else { p }.to_string()).ok();
        let (Some(card), Some(point), Some(saved)) = (path(&self.pages.wifi.card), path(&n.point), path(&n.saved)) else { return };
        if n.saved.is_empty() {
            let nothing: HashMap<String, Map> = HashMap::new();
            self.system_bus.call(NM, NM_PATH, NM, "AddAndActivateConnection", (nothing, card, point))
        } else {
            self.system_bus.call(NM, NM_PATH, NM, "ActivateConnection", (saved, card, path("").unwrap()))
        }
    }
    pub fn wifi_leave(&mut self) {
        if let Ok(p) = OwnedObjectPath::try_from(self.pages.wifi.live.clone()) {
            self.system_bus.call(NM, NM_PATH, NM, "DeactivateConnection", p)
        }
    }
    pub fn wifi_forget(&mut self, n: &Network) {
        if !n.saved.is_empty() {
            self.system_bus.call(NM, &n.saved, "org.freedesktop.NetworkManager.Settings.Connection", "Delete", ())
        }
    }
    pub fn wifi_advanced(&mut self) {
        self.leave_page();
        self.terminal(&["-T".into(), "Wi-Fi".into(), "nmtui".into()])
    }
    /// The password stays in the memory of the bar until the network has answered; it is on no command line.
    pub fn wifi_join(&mut self, password: String) {
        let name = self.pages.asking.clone();
        if name.is_empty() || !self.pages.joining.is_empty() {
            return;
        }
        self.pages.problem.clear();
        self.pages.joining = name.clone();
        self.mail.job(move || crate::system::wifi::with(&name, &password), |s: &mut Bar, said| {
            s.pages.joining.clear();
            if said.is_empty() {
                s.pages.asking.clear();
                s.end_edit()
            }
            s.pages.problem = said
        })
    }
}
