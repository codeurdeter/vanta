//! Starts the bar with all it needs, gives it orders, and ends other programs politely.
use crate::{env, folder, which};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The folder that holds "bar": above this program, installed or just built.
fn root() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    env("VANTA_ROOT").map(PathBuf::from).into_iter().chain(me.ancestors().skip(1).map(Path::to_path_buf)).find(|d| d.join("bar/shell.qml").is_file()).ok_or_else(|| "The bar is not next to this program.".into())
}
fn quickshell(root: &Path) -> Result<Command, String> {
    let qs = which("qs").or_else(|| which("quickshell")).ok_or("Missing: Quickshell")?;
    let mut run = Command::new(qs);
    run.arg("-p").arg(root.join("bar/shell.qml"));
    Ok(run)
}
pub fn private(dir: &Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

pub fn run(extension: &str) -> Result<String, String> {
    env("HYPRLAND_INSTANCE_SIGNATURE").ok_or("Start inside Hyprland.")?;
    let root = root()?;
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
    let mut secret = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut secret)).map_err(|e| e.to_string())?;
    let mut bar = quickshell(&root)?;
    bar.env("VANTA_BIN", std::env::current_exe().map_err(|e| e.to_string())?)
        .env("VANTA_BRIDGE_ROOT", bridge)
        .env("VANTA_KEEP_FULLSCREEN", env("VANTA_KEEP_FULLSCREEN").unwrap_or_else(|| "1".into()))
        .env("VANTA_SETTINGS_PATH", data.join("settings.json"))
        .env("VANTA_UI_TOKEN", secret.iter().map(|b| format!("{b:02x}")).collect::<String>())
        // The compositor closes its socket after every answer, which Quickshell reports as an error.
        .env("QT_LOGGING_RULES", ["quickshell.io.socket.warning=false".into()].into_iter().chain(env("QT_LOGGING_RULES")).collect::<Vec<String>>().join(";"));
    Err(bar.exec().to_string())
}

/// Tells something to the bar that runs.
pub fn order(words: &[&str]) -> Result<String, String> {
    let said = quickshell(&root()?)?.args(["ipc", "call", "vanta"]).args(words).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&said.stdout).trim().to_string();
    if !said.status.success() || words[0] == "page" && text != "ok" {
        return Err("The bar did not answer.".into());
    }
    Ok(String::new())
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
