//! Light of the screen and of the keys, network, drive: read from the kernel, changed through logind, without
//! starting a single program.
use crate::tell;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Lamp {
    kind: &'static str,
    dir: PathBuf,
    max: u32,
}
pub struct System {
    screen: Option<Lamp>,
    keys: Option<Lamp>,
    bus: Mutex<Option<Bus>>,
    /// When the bar last changed the light: that is no news for it.
    asked: Mutex<Option<Instant>>,
}

fn number(p: &Path) -> Option<u32> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}
fn lamp(kind: &'static str, good: impl Fn(&str) -> bool) -> Option<Lamp> {
    let mut all: Vec<_> = std::fs::read_dir(format!("/sys/class/{kind}")).ok()?.flatten().filter(|d| good(&d.file_name().to_string_lossy())).map(|d| d.path()).collect();
    all.sort();
    all.into_iter().find_map(|dir| number(&dir.join("max_brightness")).filter(|m| *m > 0).map(|max| Lamp { kind, dir, max }))
}
impl Lamp {
    fn now(&self) -> Option<u32> {
        number(&self.dir.join("brightness"))
    }
    fn percent(&self) -> Option<u32> {
        self.now().map(|v| (v as f64 * 100.0 / self.max as f64).round() as u32)
    }
}

pub enum Lit {
    Screen(i64),
    Keys(i64),
    TellKeys,
}
impl System {
    pub fn new() -> Self {
        System { screen: lamp("backlight", |_| true), keys: lamp("leds", |n| n.contains("kbd_backlight")), bus: Mutex::new(None), asked: Mutex::new(None) }
    }

    /// Says how bright it is now, then again each time something else changes it.
    pub fn watch(&'static self) {
        self.tell_keys();
        let Some(screen) = &self.screen else { return };
        tell(json!({"light": screen.percent()}));
        std::thread::spawn(move || {
            use rustix::fs::inotify;
            let Ok(eye) = inotify::init(inotify::CreateFlags::CLOEXEC) else { return };
            if inotify::add_watch(&eye, screen.dir.join("brightness"), inotify::WatchFlags::MODIFY).is_err() {
                return;
            }
            let mut told = None;
            let mut seen = [0u8; 4096];
            while rustix::io::read(&eye, &mut seen).is_ok() {
                // Several steps in a row make one piece of news.
                std::thread::sleep(Duration::from_millis(60));
                let now = screen.percent();
                let ours = self.asked.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(300));
                if now != told && !ours {
                    tell(json!({"light": now}))
                }
                told = now
            }
        });
    }
    pub fn tell_keys(&self) {
        if let Some(k) = &self.keys {
            tell(json!({"keys": {"value": k.now(), "max": k.max}}))
        }
    }

    /// Orders for the lamps, away from the bar: each takes a few milliseconds, and while one is pulled only the last value counts.
    pub fn orders(&'static self) -> std::sync::mpsc::Sender<Lit> {
        let (to, line) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(first) = line.recv() {
                let (mut screen, mut keys, mut told) = (None, None, false);
                for one in std::iter::once(first).chain(std::iter::from_fn(|| line.try_recv().ok())) {
                    match one {
                        Lit::Screen(v) => screen = Some(v),
                        Lit::Keys(v) => keys = Some(v),
                        Lit::TellKeys => told = true,
                    }
                }
                if let Some(v) = screen { self.set_screen(v) }
                if let Some(v) = keys { self.set_keys(v) }
                if told { self.tell_keys() }
            }
        });
        to
    }
    pub fn set_screen(&self, percent: i64) {
        let Some(l) = &self.screen else { return };
        let percent = percent.clamp(1, 100) as u32;
        *self.asked.lock().unwrap() = Some(Instant::now());
        self.set(l, (l.max as f64 * percent as f64 / 100.0).round().max(1.0) as u32)
    }
    pub fn set_keys(&self, value: i64) {
        if let Some(l) = &self.keys {
            self.set(l, value.clamp(0, l.max as i64) as u32)
        }
    }
    /// logind lets the person in front of the screen change it.
    fn set(&self, l: &Lamp, value: u32) {
        let name = l.dir.file_name().unwrap_or_default().to_string_lossy();
        let mut bus = self.bus.lock().unwrap();
        for _ in 0..2 {
            if bus.is_none() {
                *bus = Bus::open().map_err(|e| eprintln!("light: {e}")).ok()
            }
            match bus.as_mut().map(|b| b.set_brightness(l.kind, &name, value)) {
                Some(Ok(())) => return,
                _ => *bus = None,
            }
        }
    }

    pub fn status(&self) -> Value {
        let net = Path::new("/sys/class/net");
        let up = |name: &str| std::fs::read_to_string(net.join(name).join("operstate")).is_ok_and(|s| matches!(s.trim(), "up" | "unknown"));
        let cards: Vec<String> = std::fs::read_dir(net).map(|d| d.flatten().map(|d| d.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        // A real card has a device behind it; the others are made by programs.
        let network = cards.iter().any(|c| c != super::wifi::HOTSPOT && net.join(c).join("device").exists() && std::fs::read_to_string(net.join(c).join("carrier")).is_ok_and(|s| s.trim() == "1") && up(c));
        let routes = std::fs::read_to_string("/proc/net/fib_trie").unwrap_or_default();
        // Addresses of Tailscale are 100.64.0.0/10, and the card exists only while it runs.
        let vpn = cards.iter().any(|c| c.starts_with("tailscale")) && routes.lines().any(|l| l.trim().strip_prefix("|-- 100.").and_then(|r| r.split('.').next()?.parse::<u8>().ok()).is_some_and(|n| (64..128).contains(&n)));
        let drive = std::env::var("HOME").is_ok_and(|home| {
            let place = std::fs::canonicalize(&home).unwrap_or(home.into()).join("drive");
            std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default().lines().any(|l| l.split(' ').nth(4).is_some_and(|p| Path::new(p) == place))
        });
        let uid = rustix::process::getuid().as_raw();
        let remote = [
            format!("/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/claude-rc.service/cgroup.procs"),
            format!("/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/claude-rc.service/cgroup.procs"),
        ]
        .iter()
        .any(|p| std::fs::read_to_string(p).is_ok_and(|s| !s.trim().is_empty()));
        json!({"status": {"network": network, "ip": vpn, "drive": drive, "hotspot": up(super::wifi::HOTSPOT), "remote": remote}})
    }
}

/// The few words of D-Bus needed for one call.
struct Bus {
    line: UnixStream,
    serial: u32,
}
#[derive(Default)]
struct Words(Vec<u8>);
impl Words {
    fn align(&mut self, n: usize) {
        while self.0.len() % n != 0 {
            self.0.push(0)
        }
    }
    fn number(&mut self, v: u32) {
        self.align(4);
        self.0.extend(v.to_le_bytes())
    }
    fn text(&mut self, s: &str) {
        self.number(s.len() as u32);
        self.0.extend(s.as_bytes());
        self.0.push(0)
    }
    fn field(&mut self, code: u8, kind: u8, value: &str) {
        self.align(8);
        self.0.extend([code, 1, kind, 0]);
        if kind == b'g' {
            self.0.push(value.len() as u8);
            self.0.extend(value.as_bytes());
            self.0.push(0)
        } else {
            self.text(value)
        }
    }
}
fn call(serial: u32, silent: bool, to: &str, path: &str, interface: &str, member: &str, kinds: &str, body: &[u8]) -> Vec<u8> {
    let mut fields = Words::default();
    for (code, kind, value) in [(1, b'o', path), (2, b's', interface), (3, b's', member), (6, b's', to), (8, b'g', kinds)] {
        if !value.is_empty() {
            fields.field(code, kind, value)
        }
    }
    let mut m = Words(vec![b'l', 1, silent as u8, 1]);
    m.number(body.len() as u32);
    m.number(serial);
    m.number(fields.0.len() as u32);
    m.0.extend(fields.0);
    m.align(8);
    m.0.extend(body);
    m.0
}
impl Bus {
    fn open() -> std::io::Result<Self> {
        let mut line = UnixStream::connect("/run/dbus/system_bus_socket")?;
        line.set_read_timeout(Some(Duration::from_secs(2)))?;
        line.set_write_timeout(Some(Duration::from_secs(2)))?;
        let me: String = rustix::process::getuid().as_raw().to_string().bytes().map(|b| format!("{b:02x}")).collect();
        line.write_all(format!("\0AUTH EXTERNAL {me}\r\n").as_bytes())?;
        let mut answer = [0; 256];
        let n = line.read(&mut answer)?;
        if !answer[..n].starts_with(b"OK") {
            return Err(std::io::Error::other("refused by the system bus"));
        }
        line.write_all(b"BEGIN\r\n")?;
        line.write_all(&call(1, false, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "", &[]))?;
        let _ = line.read(&mut answer)?;
        Ok(Bus { line, serial: 1 })
    }
    fn set_brightness(&mut self, kind: &str, name: &str, value: u32) -> std::io::Result<()> {
        self.serial += 1;
        let mut body = Words::default();
        body.text(kind);
        body.text(name);
        body.number(value);
        self.line.write_all(&call(self.serial, true, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", &body.0))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_call_is_laid_out_as_the_bus_wants() {
        let m = super::call(7, true, "a.b", "/x", "i.f", "Go", "u", &[1, 0, 0, 0]);
        assert_eq!(&m[..12], &[b'l', 1, 1, 1, 4, 0, 0, 0, 7, 0, 0, 0]);
        let fields = u32::from_le_bytes(m[12..16].try_into().unwrap()) as usize;
        assert_eq!((16 + fields).next_multiple_of(8) + 4, m.len());
        assert_eq!(&m[16..27], b"\x01\x01o\0\x02\0\0\0/x\0");
    }

    #[test]
    fn status_includes_remote_field() {
        let s = super::System::new().status();
        assert!(s["status"]["remote"].is_boolean());
    }
}
