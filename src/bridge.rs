//! Between the Chrome extension and the bar, on this computer only (127.0.0.1). The extension proves who it is by its
//! origin, the bar by a secret made at each start.
use crate::settings::{web_url, Settings};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const PLACE: &str = "127.0.0.1:9999";
const SETTINGS: [&str; 11] = ["pin_tab", "unpin", "rename_pin", "reorder_pin", "set_bar", "pin_icon", "count_app", "set_clock", "set_spaces", "save_workspace", "delete_workspace"];
const ORDERS: [&str; 22] = ["shape", "activate_tab", "close_tab", "create_tab", "navigate_active", "go_back", "go_forward", "reload", "focus_or_open_pinned", "focus_browser", "new_pane", "split_tab", "merge_panes", "duplicate_tab", "mute_tab", "discard_tab", "undo_close", "open_pin", "pin_native", "move_tab", "sound", "tuck"];
const NAMED: [&str; 11] = ["shape", "sound", "tuck", "activate_tab", "close_tab", "split_tab", "duplicate_tab", "mute_tab", "discard_tab", "pin_native", "move_tab"];

struct State {
    settings: Settings,
    revision: i64,
    browser: Option<String>,
    tabs: Vec<Value>,
    last: Option<Instant>,
    initialized: bool,
    orders: VecDeque<(Instant, Value)>,
}
pub struct Bridge {
    secret: String,
    root: PathBuf,
    extension: String,
    keep_fullscreen: bool,
    state: Mutex<State>,
    news: Condvar,
}
struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: usize,
    rest: Vec<u8>,
}
type Answer = (u16, &'static str, Vec<u8>);

fn json_answer(v: Value) -> Answer {
    (200, "application/json", v.to_string().into_bytes())
}
fn refuse(code: u16) -> Answer {
    (code, "application/json", Vec::new())
}

impl State {
    fn silent(&self, seconds: u64) -> bool {
        self.last.is_none_or(|t| t.elapsed() >= Duration::from_secs(seconds))
    }
    fn pages(&self, popups: bool) -> Vec<Value> {
        let popup = |t: &Value| !matches!(t["popup"], Value::Null | Value::Bool(false));
        self.tabs.iter().filter(|t| popup(t) == popups).cloned().collect()
    }
}
impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|h| h.0 == name).map_or("", |h| &h.1)
    }
}

impl Bridge {
    pub fn new(root: PathBuf, secret: String, settings: PathBuf, keep_fullscreen: bool) -> std::io::Result<Arc<Self>> {
        let extension = std::fs::read_to_string(root.join("extension-id"))?.trim().to_string();
        let state = State { settings: Settings::read(&settings), revision: 0, browser: None, tabs: Vec::new(), last: None, initialized: false, orders: VecDeque::new() };
        Ok(Arc::new(Bridge { secret, root, extension, keep_fullscreen, state: Mutex::new(state), news: Condvar::new() }))
    }

    pub fn start(self: Arc<Self>) -> std::io::Result<()> {
        // The one from before may still be closing.
        let mut tries = 0;
        let door = loop {
            match TcpListener::bind(PLACE) {
                Ok(d) => break d,
                Err(e) if tries == 49 => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
            tries += 1
        };
        std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
            for visit in door.incoming().flatten() {
                let bridge = self.clone();
                // A burst of visits waits its turn; it never brings the service down.
                let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || bridge.serve(visit));
            }
        })?;
        Ok(())
    }

    fn serve(&self, mut visit: TcpStream) {
        let _ = visit.set_nodelay(true);
        let _ = visit.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = visit.set_write_timeout(Some(Duration::from_secs(10)));
        let Some(mut request) = head(&mut visit) else { return };
        let (code, kind, data) = self.answer(&mut request, &mut visit);
        let word = match code { 200 => "OK", 400 => "Bad Request", 403 => "Forbidden", 404 => "Not Found", 409 => "Conflict", 413 => "Too Large", _ => "Error" };
        let mut out = format!("HTTP/1.1 {code} {word}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", data.len()).into_bytes();
        out.extend(data);
        let _ = visit.write_all(&out);
        let _ = visit.shutdown(Shutdown::Write);
        // Closing with words still unread would throw the answer away.
        let _ = visit.set_read_timeout(Some(Duration::from_millis(200)));
        let mut left = [0; 4096];
        for _ in 0..64 {
            if !matches!(visit.read(&mut left), Ok(n) if n > 0) {
                break;
            }
        }
    }

    /// Chrome was just stopped on purpose: no need to wait for its silence.
    pub fn away(&self) {
        let mut s = self.lock();
        (s.last, s.initialized, s.tabs) = (None, false, Vec::new());
        s.orders.clear();
        s.revision += 1;
        self.news.notify_all()
    }
    /// An order of the bar. False: it is refused.
    pub fn order(&self, order: Value) -> bool {
        self.command(order).0 == 200
    }
    /// What the bar has to know, as soon as it is something else than `since`; after ten seconds at most.
    pub fn next(&self, since: i64) -> (i64, Value) {
        let s = self.news.wait_timeout_while(self.lock(), Duration::from_secs(10), |s| s.revision == since).unwrap().0;
        (s.revision, self.told(&s))
    }
    fn told(&self, s: &State) -> Value {
        json!({"tabs": s.pages(false), "popups": s.pages(true), "online": !s.silent(20), "settings": s.settings.data, "extension": self.extension})
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    fn is_bar(&self, r: &Request) -> bool {
        let told = r.header("x-vanta-ui").as_bytes();
        !self.secret.is_empty() && told.len() == self.secret.len() && told.iter().zip(self.secret.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
    }

    fn answer(&self, r: &mut Request, visit: &mut TcpStream) -> Answer {
        if r.header("host") != PLACE {
            return refuse(403);
        }
        match r.method.as_str() {
            "GET" => self.get(r),
            "POST" if r.path == "/ui/command" => {
                if !self.is_bar(r) {
                    return refuse(403);
                }
                match body(r, visit, 65536) {
                    Ok(b) => self.command(b),
                    Err(code) => refuse(code),
                }
            }
            "POST" => {
                if r.header("origin") != format!("chrome-extension://{}", self.extension) || r.header("x-vanta-bridge") != self.extension {
                    return refuse(403);
                }
                {
                    // The first browser stays the one of the bar as long as it answers.
                    let who: String = r.header("x-vanta-browser").chars().take(64).collect();
                    let mut s = self.lock();
                    if s.browser.as_ref() != Some(&who) && !s.silent(12) {
                        return refuse(409);
                    }
                    s.browser = Some(who)
                }
                match (body(r, visit, 2_000_000), r.path.as_str()) {
                    (Err(code), _) => refuse(code),
                    (Ok(Value::Array(tabs)), "/state") => self.tabs(tabs),
                    (Ok(_), "/poll") => self.orders(),
                    _ => refuse(404),
                }
            }
            _ => refuse(404),
        }
    }

    fn get(&self, r: &Request) -> Answer {
        match r.path.as_str() {
            "/ui/state" | "/ui/events" => {
                if !self.is_bar(r) {
                    return refuse(403);
                }
                let mut s = self.lock();
                let events = r.path == "/ui/events";
                if events {
                    let since = r.query.split('&').find_map(|p| p.strip_prefix("since=")).unwrap_or("-1");
                    let Ok(since) = since.parse::<i64>() else { return refuse(400) };
                    s = self.news.wait_timeout_while(s, Duration::from_secs(10), |s| s.revision == since).unwrap().0
                }
                let mut told = json!({"tabs": s.pages(false), "popups": s.pages(true), "online": !s.silent(20)});
                if events {
                    told["revision"] = s.revision.into();
                    told["settings"] = s.settings.data.clone();
                    told["extension"] = self.extension.as_str().into()
                }
                json_answer(told)
            }
            "/health" => json_answer(json!({"ready": true})),
            path => {
                for (name, kind) in [("update.xml", "text/xml"), ("extension.crx", "application/x-chrome-extension")] {
                    if path == format!("/ext/{}/{name}", self.extension) {
                        return std::fs::read(self.root.join("ext").join(&self.extension).join(name)).map_or(refuse(404), |data| (200, kind, data));
                    }
                }
                refuse(404)
            }
        }
    }

    fn command(&self, mut b: Value) -> Answer {
        let Some(op) = b["op"].as_str().map(str::to_string) else { return refuse(400) };
        let mut s = self.lock();
        if SETTINGS.contains(&op.as_str()) {
            let tabs = s.pages(false);
            return match s.settings.apply(&op, &b, &tabs) {
                Ok(()) => {
                    s.revision += 1;
                    self.news.notify_all();
                    json_answer(json!({}))
                }
                Err("disk") => refuse(500),
                Err(_) => refuse(400),
            };
        }
        if op == "restore_workspace" {
            let Some(panes) = s.settings.data["workspaces"].as_array().and_then(|w| w.iter().find(|w| w["name"] == b["name"])).map(|w| w["panes"].clone()) else { return refuse(400) };
            b = json!({"op": op, "panes": panes})
        } else if !sound(&op, &b) {
            return refuse(400);
        }
        if s.orders.len() == 64 {
            s.orders.pop_front();
        }
        s.orders.push_back((Instant::now(), b));
        self.news.notify_all();
        json_answer(json!({}))
    }

    fn tabs(&self, tabs: Vec<Value>) -> Answer {
        let tabs: Vec<Value> = tabs.into_iter().filter(|t| t["id"].is_i64()).collect();
        let mut s = self.lock();
        let changed = s.silent(20) || s.tabs != tabs;
        s.tabs = tabs;
        s.last = Some(Instant::now());
        s.initialized = true;
        if changed {
            s.revision += 1;
            self.news.notify_all()
        }
        json_answer(json!({}))
    }

    fn orders(&self) -> Answer {
        let s = self.lock();
        // A service that has just started asks for the tabs at once instead of after a full wait.
        let wait = Duration::from_millis(if s.initialized { 10_000 } else { 200 });
        let mut s = self.news.wait_timeout_while(s, wait, |s| s.orders.is_empty()).unwrap().0;
        if s.initialized {
            let away = s.silent(20);
            s.last = Some(Instant::now());
            if away {
                s.revision += 1;
                self.news.notify_all()
            }
        }
        let orders: Vec<Value> = s.orders.drain(..).filter(|o| o.0.elapsed() < Duration::from_secs(15)).map(|o| o.1).collect();
        json_answer(json!({"commands": orders, "needState": !s.initialized, "keepFullscreen": self.keep_fullscreen}))
    }
}

/// Is this order complete, with the right kinds of values?
fn sound(op: &str, b: &Value) -> bool {
    let none = |k: &str| b.get(k).is_none();
    ORDERS.contains(&op)
        && (!NAMED.contains(&op) || b["id"].is_i64())
        && (op != "sound" || (b["volume"].is_null() || b["volume"].as_i64().is_some_and(|v| (0..=100).contains(&v))) && (none("mute") || b["mute"].is_boolean()))
        && (none("play") || b["play"].is_boolean())
        && (none("step") || matches!(b["step"].as_i64(), Some(1 | -1)))
        && (none("time") || b["time"].as_f64().is_some_and(|t| (0.0..1e9).contains(&t)))
        && (op != "move_tab" || b["index"].as_i64().is_some_and(|i| i >= 0))
        && (none("windowId") || b["windowId"].is_i64())
        && (none("url") || web_url(&b["url"]) || b["url"].as_str().is_some_and(|u| u.starts_with("chrome://")))
        && (op != "merge_panes" || none("windowIds") || b["windowIds"].as_array().is_some_and(|w| w.iter().all(Value::is_i64)))
}

fn head(visit: &mut TcpStream) -> Option<Request> {
    let mut data = Vec::with_capacity(2048);
    let mut part = [0; 4096];
    let end = loop {
        let n = visit.read(&mut part).ok().filter(|n| *n > 0)?;
        let from = data.len().saturating_sub(3);
        data.extend(&part[..n]);
        if let Some(i) = data[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break from + i;
        }
        if data.len() > 32768 {
            return None;
        }
    };
    let text = std::str::from_utf8(&data[..end]).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (path, query) = (path.to_string(), query.to_string());
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let body = headers.iter().find(|h| h.0 == "content-length").and_then(|h| h.1.parse().ok()).unwrap_or(0);
    Some(Request { method, path, query, headers, body, rest: data[end + 4..].to_vec() })
}

fn body(r: &mut Request, visit: &mut TcpStream, most: usize) -> Result<Value, u16> {
    if r.body == 0 || r.body > most {
        return Err(413);
    }
    let mut data = std::mem::take(&mut r.rest);
    let have = data.len().min(r.body);
    data.resize(r.body, 0);
    visit.read_exact(&mut data[have..]).map_err(|_| 400u16)?;
    serde_json::from_slice(&data).map_err(|_| 400)
}
