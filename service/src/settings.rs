//! What the bar remembers for good, in one file. No browsing history, no token.
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub fn web_url(v: &Value) -> bool {
    let Some(u) = v.as_str().filter(|u| u.chars().count() <= 8192) else { return false };
    let Some((scheme, rest)) = u.split_once("://") else { return false };
    let place = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if place.starts_with('[') { place.split_once(']').map_or("", |p| p.0) } else { place.split(':').next().unwrap_or("") };
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") && !host.is_empty() && !place.contains('@')
}
fn app_id(v: &Value) -> bool {
    v.as_str().is_some_and(|s| (1..=200).contains(&s.chars().count()) && s.chars().all(|c| c.is_alphanumeric() || "_.+-".contains(c)))
}
fn icon(v: &Value) -> bool {
    let Some((kind, data)) = v.as_str().and_then(|s| s.strip_prefix("data:image/")).and_then(|s| s.split_once(";base64,")) else { return false };
    ["png", "jpeg", "webp", "gif", "x-icon", "vnd.microsoft.icon"].contains(&kind) && (1..=24000).contains(&data.len()) && data.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
}
fn text(v: &Value, most: usize) -> bool {
    v.as_str().is_some_and(|s| (1..=most).contains(&s.chars().count()))
}
fn clock(v: &Value) -> bool {
    text(&v["format"], 80) && v["names"].as_array().is_some_and(|n| matches!(n.len(), 0 | 7) && n.iter().all(|n| text(n, 24)))
}
/// Named groups of pages: none, or at least two with different identities.
fn spaces(v: &Value) -> bool {
    let Some(all) = v.as_array().filter(|a| a.len() != 1 && a.len() <= 12) else { return false };
    let id = |s: &Value| s["id"].as_str().filter(|i| (1..=32).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())).map(str::to_string);
    let mut ids: Vec<_> = all.iter().filter_map(id).collect();
    ids.sort();
    ids.dedup();
    ids.len() == all.len() && all.iter().all(|s| text(&s["name"], 24))
}
fn only(v: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().map(|k| (k.to_string(), v[*k].clone())).collect())
}
fn list(v: &Value, most: usize, good: impl Fn(&Value) -> bool) -> Value {
    v.as_array().map_or(json!([]), |a| a.iter().filter(|x| good(x)).take(most).cloned().collect())
}
fn pin(v: &Value) -> bool {
    v["id"].is_string() && v["name"].is_string() && web_url(&v["url"])
}
fn group(v: &Value) -> bool {
    v["name"].is_string() && v["panes"].as_array().is_some_and(|p| p.iter().all(|p| p.as_array().is_some_and(|p| p.iter().all(web_url))))
}
fn short(s: &str, most: usize) -> String {
    s.chars().take(most).collect()
}

pub struct Settings {
    path: PathBuf,
    pub data: Value,
}
type Refused = &'static str;

impl Settings {
    pub fn read(path: &Path) -> Self {
        let raw: Value = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let mut data = json!({"pins": list(&raw["pins"], 256, pin), "workspaces": list(&raw["workspaces"], 64, group), "width": 240, "compact": raw["compact"] == true, "used": {}, "spaces": []});
        if let Some(w) = raw["width"].as_i64() {
            data["width"] = w.clamp(180, 8000).into()
        }
        if clock(&raw["clock"]) {
            data["clock"] = only(&raw["clock"], &["format", "names"])
        }
        if spaces(&raw["spaces"]) {
            data["spaces"] = raw["spaces"].as_array().unwrap().iter().map(|s| only(s, &["id", "name"])).collect()
        }
        if let Some(used) = raw["used"].as_object() {
            data["used"] = Value::Object(used.iter().filter(|(k, n)| app_id(&Value::from(k.as_str())) && n.as_i64().is_some_and(|n| n > 0)).map(|(k, n)| (k.clone(), n.clone())).collect::<Map<_, _>>())
        }
        Settings { path: path.to_path_buf(), data }
    }

    /// The new file takes the place of the old one in one step: never half of one.
    fn save(&self) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?
        }
        let part = self.path.with_extension(format!("part{}", std::process::id()));
        let done = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part).and_then(|mut f| f.write_all(self.data.to_string().as_bytes())).and_then(|_| std::fs::rename(&part, &self.path));
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done
    }

    fn all(&mut self, key: &str) -> &mut Vec<Value> {
        self.data[key].as_array_mut().unwrap()
    }

    pub fn apply(&mut self, op: &str, body: &Value, tabs: &[Value]) -> Result<(), Refused> {
        let id = &body["pinId"];
        let name = body["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
        match op {
            "pin_tab" => {
                let tab = tabs.iter().find(|t| t["id"] == body["id"]).filter(|t| web_url(&t["url"])).ok_or("web page required")?;
                if self.all("pins").len() >= 256 {
                    return Err("too many pins");
                }
                if !self.all("pins").iter().any(|p| p["url"] == tab["url"]) {
                    let name = tab["title"].as_str().filter(|t| !t.is_empty()).or(tab["url"].as_str()).unwrap_or("");
                    let new = json!({"id": random()?, "url": tab["url"], "name": short(name, 120)});
                    self.all("pins").push(new)
                }
            }
            "pin_icon" => {
                if !icon(&body["icon"]) {
                    return Err("invalid icon");
                }
                self.all("pins").iter_mut().filter(|p| p["id"] == *id).for_each(|p| p["icon"] = body["icon"].clone())
            }
            "unpin" => self.all("pins").retain(|p| p["id"] != *id),
            "rename_pin" => {
                let name = short(name.ok_or("name required")?, 120);
                self.all("pins").iter_mut().filter(|p| p["id"] == *id).for_each(|p| p["name"] = name.clone().into())
            }
            "reorder_pin" => {
                let pins = self.all("pins");
                let (from, to) = pins.iter().position(|p| p["id"] == *id).zip(body["index"].as_i64()).ok_or("invalid pin position")?;
                let one = pins.remove(from);
                pins.insert(to.clamp(0, pins.len() as i64) as usize, one)
            }
            "set_bar" => {
                if !body["width"].is_null() {
                    self.data["width"] = body["width"].as_i64().ok_or("invalid width")?.clamp(180, 8000).into()
                }
                if !body["compact"].is_null() {
                    self.data["compact"] = (body["compact"] == true).into()
                }
            }
            // Only a number of openings for each application, to list the usual ones first.
            "count_app" => {
                if !app_id(&body["id"]) {
                    return Err("invalid application");
                }
                let used = self.data["used"].as_object_mut().unwrap();
                let key = body["id"].as_str().unwrap();
                let n = used.get(key).and_then(Value::as_i64).unwrap_or(0) + 1;
                used.insert(key.into(), n.into());
                if used.len() > 200 {
                    let least = used.iter().min_by_key(|(_, n)| n.as_i64()).map(|(k, _)| k.clone()).unwrap();
                    used.remove(&least);
                }
            }
            "set_clock" => {
                if !clock(body) {
                    return Err("invalid date format");
                }
                self.data["clock"] = only(body, &["format", "names"])
            }
            "set_spaces" => {
                if !spaces(&body["spaces"]) {
                    return Err("invalid spaces");
                }
                self.data["spaces"] = body["spaces"].as_array().unwrap().iter().map(|s| only(s, &["id", "name"])).collect()
            }
            "save_workspace" => {
                let name = short(name.ok_or("name required")?, 80);
                let mut panes: Vec<(&Value, Vec<Value>)> = Vec::new();
                for t in tabs.iter().filter(|t| web_url(&t["url"])) {
                    match panes.iter_mut().find(|p| p.0 == &t["windowId"]) {
                        Some(p) => p.1.push(t["url"].clone()),
                        None => panes.push((&t["windowId"], vec![t["url"].clone()])),
                    }
                }
                if panes.is_empty() {
                    return Err("no web page");
                }
                let panes: Vec<Vec<Value>> = panes.into_iter().take(16).map(|p| p.1.into_iter().take(128).collect()).collect();
                let groups = self.all("workspaces");
                groups.retain(|w| w["name"] != name.as_str());
                if groups.len() >= 64 {
                    return Err("too many saved groups");
                }
                groups.push(json!({"name": name, "panes": panes}))
            }
            "delete_workspace" => self.all("workspaces").retain(|w| w["name"] != body["name"]),
            _ => return Err("unknown"),
        }
        self.save().map_err(|_| "disk")
    }
}

fn random() -> Result<String, Refused> {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|_| "disk")?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_web_addresses() {
        for good in ["https://a.b/c", "HTTP://localhost:80", "https://[::1]:3/x?y@z"] {
            assert!(web_url(&json!(good)), "{good}")
        }
        for bad in ["ftp://a", "https://", "https://user@a.b", "javascript:1", "file:///etc", "https://:80/"] {
            assert!(!web_url(&json!(bad)), "{bad}")
        }
    }
    #[test]
    fn what_is_saved_comes_back_and_nonsense_is_refused() {
        let dir = std::env::temp_dir().join(format!("vanta-test-{}", random().unwrap()));
        let path = dir.join("settings.json");
        let mut s = Settings::read(&path);
        assert_eq!((s.data["width"].as_i64(), s.data["compact"].as_bool()), (Some(240), Some(false)));
        let tabs = [json!({"id": 1, "windowId": 5, "url": "https://a.b/", "title": "A"}), json!({"id": 2, "windowId": 6, "url": "https://c.d/"})];
        s.apply("set_bar", &json!({"width": 90000, "compact": true}), &tabs).unwrap();
        s.apply("count_app", &json!({"id": "org.app-1"}), &tabs).unwrap();
        s.apply("count_app", &json!({"id": "org.app-1"}), &tabs).unwrap();
        s.apply("pin_tab", &json!({"id": 1}), &tabs).unwrap();
        s.apply("save_workspace", &json!({"name": " Work "}), &tabs).unwrap();
        s.apply("set_spaces", &json!({"spaces": [{"id": "a", "name": "A", "x": 1}, {"id": "b", "name": "B"}]}), &tabs).unwrap();
        s.apply("set_clock", &json!({"format": "HH:mm", "names": [], "op": "x"}), &tabs).unwrap();
        for (op, body) in [("set_bar", json!({"width": 1.5})), ("set_spaces", json!({"spaces": [{"id": "a", "name": "A"}]})), ("set_spaces", json!({"spaces": [{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]})), ("count_app", json!({"id": "a b"})), ("pin_tab", json!({"id": 9})), ("set_clock", json!({"format": "", "names": []}))] {
            assert!(s.apply(op, &body, &tabs).is_err(), "{op}")
        }
        let again = Settings::read(&path).data;
        assert_eq!(again, s.data);
        assert_eq!((again["width"].as_i64(), again["used"]["org.app-1"].as_i64()), (Some(8000), Some(2)));
        assert_eq!(again["workspaces"][0], json!({"name": "Work", "panes": [["https://a.b/"], ["https://c.d/"]]}));
        assert_eq!(again["spaces"][0], json!({"id": "a", "name": "A"}));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
