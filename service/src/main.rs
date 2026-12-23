//! One line of JSON per event on standard output, one per order on standard input. It ends with the bar.
mod bridge;
mod settings;
mod system;
mod tray;
use serde_json::Value;
use std::io::{BufRead, Write};

pub fn tell(event: Value) {
    let mut out = std::io::stdout().lock();
    // The bar is gone: nothing left to do.
    if writeln!(out, "{event}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0)
    }
}

fn main() {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let mut link = None;
    if let (Some(root), Some(secret)) = (env("VANTA_BRIDGE_ROOT"), env("VANTA_UI_TOKEN")) {
        let settings = env("VANTA_SETTINGS_PATH").unwrap_or_else(|| env("XDG_CONFIG_HOME").unwrap_or_else(|| env("HOME").unwrap_or_default() + "/.config") + "/vanta/settings.json");
        match bridge::Bridge::new(root.into(), secret, settings.into(), env("VANTA_KEEP_FULLSCREEN").as_deref() == Some("1")).and_then(|b| b.clone().start().map(|_| b)) {
            Ok(b) => link = Some(b),
            Err(e) => {
                eprintln!("bridge: {e}");
                std::process::exit(1)
            }
        }
    }
    let system: &'static system::System = Box::leak(Box::new(system::System::new()));
    system.watch();
    let tray = tray::Tray::default();
    if tray::x11_runs() {
        tray.start()
    }
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(order) = serde_json::from_str::<Value>(&line) else { continue };
        let n = |k: &str| order[k].as_i64().unwrap_or(0);
        match order["op"].as_str() {
            Some("light") => system.set_screen(n("value")),
            Some("keys") => system.set_keys(n("value")),
            Some("status") => {
                system.tell_keys();
                tell(system.status())
            }
            Some("away") => {
                if let Some(b) = &link {
                    b.away()
                }
            }
            Some("x11") => tray.start(),
            Some("tray") => tray.click(n("id") as u32, n("button") as u8, n("x") as i16, n("y") as i16, n("times").clamp(1, 2)),
            _ => {}
        }
    }
}
