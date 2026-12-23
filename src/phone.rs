//! The phone, through KDE Connect: "vanta-service phone list | ring ID | pair ID | accept ID | unpair ID | page ID URL |
//! file ID". "list" prints JSON; the others print nothing, or one short reason.
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::{connection::Builder, Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};
use zbus::MatchRule;

const NAME: &str = "org.kde.kdeconnect";
const ROOT: &str = "/modules/kdeconnect";
const DEV: &str = "org.kde.kdeconnect.device";
const DAEMON: &str = "org.kde.kdeconnect.daemon";
type Facts = HashMap<String, OwnedValue>;

fn facts(bus: &Connection, path: &str, face: &str) -> Facts {
    bus.call_method(Some(NAME), path, Some("org.freedesktop.DBus.Properties"), "GetAll", &(face,)).ok().and_then(|m| m.body().deserialize().ok()).unwrap_or_default()
}
fn yes(f: &Facts, k: &str) -> bool {
    f.get(k).and_then(|v| bool::try_from(v).ok()).unwrap_or(false)
}
fn text(f: &Facts, k: &str) -> Option<String> {
    f.get(k).and_then(|v| <&str>::try_from(v).ok()).map(str::to_string)
}

fn listing(bus: &Connection) -> zbus::Result<Json> {
    // Looks around again each time the panel asks.
    let _ = bus.call_method(Some(NAME), ROOT, Some(DAEMON), "forceOnNetworkChange", &());
    let ids: Vec<String> = bus.call_method(Some(NAME), ROOT, Some(DAEMON), "devices", &(false, false))?.body().deserialize()?;
    let mut found = Vec::new();
    for id in ids {
        let path = format!("{ROOT}/devices/{id}");
        let d = facts(bus, &path, DEV);
        let (paired, near, asked, asks) = (yes(&d, "isPaired"), yes(&d, "isReachable"), yes(&d, "isPairRequested"), yes(&d, "isPairRequestedByPeer"));
        if !paired && !near {
            continue;
        }
        let b = if paired && near { facts(bus, &format!("{path}/battery"), &format!("{DEV}.battery")) } else { Facts::new() };
        let charge = b.get("charge").and_then(|v| i32::try_from(v).ok()).unwrap_or(-1);
        let name = text(&d, "name").unwrap_or_else(|| "?".into());
        let code = if asked || asks { text(&d, "verificationKey").unwrap_or_default() } else { String::new() };
        found.push(((!paired, !near, name.clone()), json!({"id": id, "name": name, "type": text(&d, "type").unwrap_or_default(), "paired": paired, "near": near, "asked": asked, "asks": asks, "code": code, "charge": charge, "charging": yes(&b, "isCharging")})));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found.into_iter().map(|f| f.1).collect())
}

/// The file chooser of the desktop.
fn pick(bus: &Connection) -> zbus::Result<Vec<String>> {
    let (face, token) = ("org.freedesktop.portal.Request", format!("vanta{}", std::process::id()));
    let me = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(face)?.member("Response")?.path(format!("/org/freedesktop/portal/desktop/request/{me}/{token}"))?.build().to_owned();
    let mut answers = MessageIterator::for_match_rule(rule, bus, Some(4))?;
    let options = HashMap::from([("handle_token", Value::from(token.as_str())), ("multiple", Value::from(true))]);
    bus.call_method(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.portal.FileChooser"), "OpenFile", &("", "Send to the phone", options))?;
    let Some(answer) = answers.next() else { return Ok(Vec::new()) };
    let (code, mut said): (u32, Facts) = answer?.body().deserialize()?;
    Ok(if code == 0 { said.remove("uris").and_then(|u| Vec::<String>::try_from(u).ok()).unwrap_or_default() } else { Vec::new() })
}

fn order(what: &str, id: &str, more: &str) -> zbus::Result<String> {
    let bus = Builder::session()?.method_timeout(Duration::from_secs(4)).build()?;
    if what == "list" {
        return listing(&bus).map(|l| l.to_string());
    }
    if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Ok("Unknown phone".into());
    }
    let path = format!("{ROOT}/devices/{id}");
    let share = |url: &str| bus.call_method(Some(NAME), format!("{path}/share"), Some(format!("{DEV}.share")), "shareUrl", &(url,)).map(|_| ());
    match what {
        "ring" => bus.call_method(Some(NAME), format!("{path}/findmyphone"), Some(format!("{DEV}.findmyphone")), "ring", &()).map(|_| ())?,
        "pair" => bus.call_method(Some(NAME), path.as_str(), Some(DEV), "requestPairing", &()).map(|_| ())?,
        "accept" => bus.call_method(Some(NAME), path.as_str(), Some(DEV), "acceptPairing", &()).map(|_| ())?,
        "unpair" => bus.call_method(Some(NAME), path.as_str(), Some(DEV), "unpair", &()).map(|_| ())?,
        "page" => share(more)?,
        "file" => pick(&bus)?.iter().try_for_each(|u| share(u))?,
        _ => return Ok("Unknown command".into()),
    }
    Ok(String::new())
}

pub fn run(what: &str, id: &str, more: &str) -> String {
    order(what, id, more).unwrap_or_else(|e| if what == "list" { "[]".into() } else { crate::reason(&e) })
}
