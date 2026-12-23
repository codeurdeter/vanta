//! What runs beside the bar, all the time: one line of JSON per event on standard output, one per order on standard
//! input. It ends with the bar.
use crate::{bridge::Bridge, env, folder, system::System, tell, tray};
use serde_json::Value;
use std::io::BufRead;

pub fn run() -> Result<String, String> {
    let mut link = None;
    if let (Some(root), Some(secret)) = (env("VANTA_BRIDGE_ROOT"), env("VANTA_UI_TOKEN")) {
        let settings = env("VANTA_SETTINGS_PATH").map_or_else(|| folder("XDG_CONFIG_HOME", ".config").join("vanta/settings.json"), Into::into);
        let bridge = Bridge::new(root.into(), secret, settings, env("VANTA_KEEP_FULLSCREEN").as_deref() == Some("1")).map_err(|e| format!("bridge: {e}"))?;
        bridge.clone().start().map_err(|e| format!("bridge: {e}"))?;
        link = Some(bridge)
    }
    let system: &'static System = Box::leak(Box::new(System::new()));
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
    Ok(String::new())
}
