//! Joins a protected Wi-Fi network: "vanta-service wifi NAME", with the password on standard input. Prints nothing when
//! connected, otherwise one short reason. A failed attempt leaves no saved network.
use std::collections::HashMap;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

const NM: &str = "org.freedesktop.NetworkManager";
/// The second card, made by vanta-hotspot to share the connection: never the one that joins a network.
pub const HOTSPOT: &str = "hotspot0";
const ROOT: &str = "/org/freedesktop/NetworkManager";
type Settings<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

fn read<T: TryFrom<OwnedValue>>(bus: &Connection, path: &str, face: &str, name: &str) -> Option<T> {
    let answer = bus.call_method(Some(NM), path, Some("org.freedesktop.DBus.Properties"), "Get", &(face, name)).ok()?;
    T::try_from(answer.body().deserialize::<OwnedValue>().ok()?).ok()
}

/// The strongest point of this network: its card, itself, and whether it only knows WPA3.
fn find(bus: &Connection, name: &str) -> zbus::Result<Option<(OwnedObjectPath, OwnedObjectPath, bool)>> {
    let cards: Vec<OwnedObjectPath> = bus.call_method(Some(NM), ROOT, Some(NM), "GetDevices", &())?.body().deserialize()?;
    let wireless = format!("{NM}.Device.Wireless");
    let Some(card) = cards.into_iter().find(|c| read::<u32>(bus, c, &format!("{NM}.Device"), "DeviceType") == Some(2) && read::<String>(bus, c, &format!("{NM}.Device"), "Interface").as_deref() != Some(HOTSPOT)) else { return Ok(None) };
    let points: Vec<OwnedObjectPath> = bus.call_method(Some(NM), &card, Some(&*wireless), "GetAllAccessPoints", &())?.body().deserialize()?;
    let face = format!("{NM}.AccessPoint");
    let best = points.into_iter().filter(|p| read::<Vec<u8>>(bus, p, &face, "Ssid").is_some_and(|s| s == name.as_bytes())).max_by_key(|p| read::<u8>(bus, p, &face, "Strength").unwrap_or(0));
    Ok(best.map(|p| {
        let keys: u32 = read(bus, &p, &face, "RsnFlags").unwrap_or(0);
        (card, p, keys & 0x400 != 0 && keys & 0x100 == 0)
    }))
}

fn profile<'a>(name: &'a str, password: &'a str, id: &'a str, wpa3: bool) -> Settings<'a> {
    let auto = || HashMap::from([("method", Value::from("auto"))]);
    HashMap::from([
        ("connection", HashMap::from([("id", Value::from(name)), ("uuid", id.into()), ("type", "802-11-wireless".into())])),
        ("802-11-wireless", HashMap::from([("ssid", Value::from(name.as_bytes().to_vec()))])),
        ("802-11-wireless-security", HashMap::from([("key-mgmt", Value::from(if wpa3 { "sae" } else { "wpa-psk" })), ("psk", password.into())])),
        ("ipv4", auto()),
        ("ipv6", auto()),
    ])
}

fn join(name: &str, password: &str) -> zbus::Result<String> {
    let bus = Connection::system()?;
    let Some((card, point, wpa3)) = find(&bus, name)? else { return Ok("This network is out of reach".into()) };
    if !wpa3 && password.chars().count() < 8 {
        return Ok("The password has at least 8 characters".into());
    }
    // Listened to before asking: the answer may come at once.
    let face = format!("{NM}.Connection.Active");
    let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(face.as_str())?.member("StateChanged")?.build().to_owned();
    let (say, news) = channel();
    let told = MessageIterator::for_match_rule(rule, &bus, Some(32))?;
    std::thread::spawn(move || {
        for m in told.flatten() {
            let path = m.header().path().map(|p| p.to_string()).unwrap_or_default();
            if let Ok(what) = m.body().deserialize::<(u32, u32)>() {
                if say.send((path, what)).is_err() {
                    break;
                }
            }
        }
    });
    let id = std::fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap_or_default();
    let answer = bus.call_method(Some(NM), ROOT, Some(NM), "AddAndActivateConnection", &(profile(name, password, id.trim(), wpa3), &card, &point))?;
    let (saved, live): (OwnedObjectPath, OwnedObjectPath) = answer.body().deserialize()?;
    let end = Instant::now() + Duration::from_secs(40);
    let mut now = read::<u32>(&bus, &live, &face, "State").map(|s| (s, 0));
    let failed = loop {
        match now {
            Some((2, _)) => return Ok(String::new()),
            // No secrets, refused, or thrown out by the network: what a wrong password looks like.
            Some((4, why)) => break if [3, 9, 10].contains(&why) { "Wrong password" } else { "Could not connect" },
            _ => {}
        }
        match news.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((path, what)) => now = (path == live.as_str()).then_some(what),
            Err(_) => break "No answer from this network",
        }
    };
    let _ = bus.call_method(Some(NM), &saved, Some("org.freedesktop.NetworkManager.Settings.Connection"), "Delete", &());
    Ok(failed.into())
}

/// Nothing once connected, otherwise what went wrong.
pub fn with(name: &str, password: &str) -> String {
    join(name, password).unwrap_or_else(|e| crate::reason(&e))
}
