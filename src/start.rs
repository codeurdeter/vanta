//! Starts the bar with all it needs, gives it orders, and ends other programs politely.
use crate::{env, folder};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn private(dir: &Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// The settings of the user, and where the bridge has what it needs.
fn places(extension: &str) -> Result<(PathBuf, PathBuf), String> {
    env("HYPRLAND_INSTANCE_SIGNATURE").ok_or("Start inside Hyprland.")?;
    let data = folder("XDG_CONFIG_HOME", ".config").join("vanta");
    private(&data)?;
    let known = |dir: &Path| std::fs::metadata(dir.join("extension-id")).is_ok_and(|f| f.len() > 0);
    let bridge = if extension.len() == 32 && extension.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
        std::fs::write(data.join("extension-id"), format!("{extension}\n")).map_err(|e| e.to_string())?;
        data.clone()
    } else if extension.is_empty() {
        env("VANTA_BRIDGE_ROOT").map(PathBuf::from).filter(|d| known(d)).or_else(|| known(&data).then(|| data.clone())).ok_or("vanta start EXTENSION_ID, the one that chrome://extensions shows.")?
    } else {
        return Err("This is not the ID of an extension.".into());
    };
    // Open pages and their places, to find them again after a restart.
    private(&folder("XDG_STATE_HOME", ".local/state").join("vanta"))?;
    Ok((data, bridge))
}
pub fn run(extension: &str) -> Result<String, String> {
    let (data, root) = places(extension)?;
    let settings = env("VANTA_SETTINGS_PATH").map_or_else(|| data.join("settings.json"), PathBuf::from);
    let bridge = crate::chrome::bridge::Bridge::new(root, settings, env("VANTA_KEEP_FULLSCREEN").is_none_or(|v| v == "1")).map_err(|e| format!("bridge: {e}"))?;
    bridge.clone().start().map_err(|e| format!("bridge: {e}"))?;
    crate::bar::run::run(bridge)
}

/// Tells something to the bar that runs.
pub fn order(words: &[&str]) -> Result<String, String> {
    let mut said = String::new();
    let mut ask = || {
        let mut line = std::os::unix::net::UnixStream::connect(crate::bar::run::door())?;
        line.set_read_timeout(Some(Duration::from_secs(3)))?;
        writeln!(line, "{}", words.join(" ").replace('\n', " "))?;
        line.read_to_string(&mut said)
    };
    if ask().is_ok() && said == "ok\n" { Ok(String::new()) } else { Err("The bar did not answer.".into()) }
}

/// Asks a program to end, then waits for it: 15 seconds at most.
pub fn stop(pid: &str) -> Result<String, String> {
    use rustix::process::{kill_process, test_kill_process, Pid, Signal};
    let Some(pid) = pid.parse().ok().filter(|p| *p > 1).and_then(Pid::from_raw) else { return Ok(String::new()) };
    let _ = kill_process(pid, Signal::TERM);
    for _ in 0..150 {
        if test_kill_process(pid).is_err() {
            return Ok(String::new());
        }
        std::thread::sleep(Duration::from_millis(100))
    }
    Err("Still running.".into())
}
