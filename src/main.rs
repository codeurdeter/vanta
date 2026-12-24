//! Everything the bar needs that is not drawing. The first word says what to do:
//!   start [EXTENSION_ID]          the bar itself
//!   toggle | url | search | …     an order to the bar that runs;  page URL: shows this page
//!   link                          runs with the bar: Chrome, light, keys, tray; JSON lines in and out
//!   history                       pages visited in Chrome, best first
//!   files projects | find WORDS | open PATH [project]
//!   clip watch | list | paste ID MODS ADDRESS | forget ID | clear
//!   ask new [SESSION] | resume SESSION
//!   wifi NAME                     joins a network, the password on standard input
//!   phone list | ring ID | pair ID | accept ID | unpair ID | page ID URL | file ID
//!   battery FOLDER [LOW HIGH]     what the battery says; between which levels it charges
//!   frame "X,Y WxH"             shape of what is shown there, without the black around it
//!   stop PID                      ends a program and waits until it is gone
//!   pack SOURCE FOLDER            the signed extension, for the installer
mod ask;
mod bar;
mod battery;
mod bridge;
mod clip;
mod files;
mod frame;
mod history;
mod link;
mod pack;
mod phone;
mod settings;
mod start;
mod system;
mod tray;
mod wifi;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};

type Ears = Box<dyn Fn(Value) + Send + Sync>;
static EARS: std::sync::OnceLock<Ears> = std::sync::OnceLock::new();
/// In the bar itself, news go straight to it.
pub fn hear(ears: Ears) {
    let _ = EARS.set(ears);
}
pub fn tell(event: Value) {
    if let Some(ears) = EARS.get() {
        return ears(event);
    }
    let mut out = std::io::stdout().lock();
    // The bar is gone: nothing left to do.
    if writeln!(out, "{event}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0)
    }
}

/// A variable of the session, when it says something.
pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
/// One of the user's own folders: the one of the session, or its usual place at home.
pub fn folder(name: &str, usual: &str) -> PathBuf {
    env(name).map_or_else(|| Path::new(&env("HOME").unwrap_or_default()).join(usual), PathBuf::from)
}
/// Where a program is.
pub fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&env("PATH")?).map(|d| d.join(name)).find(|f| rustix::fs::access(f, rustix::fs::Access::EXEC_OK).is_ok() && f.is_file())
}

/// What went wrong, in the words of the program that refused.
pub fn reason(e: &zbus::Error) -> String {
    let said = match e {
        zbus::Error::MethodError(_, Some(text), _) => text.clone(),
        e => e.to_string(),
    };
    said.rsplit(": ").next().unwrap_or_default().to_string()
}

fn main() {
    let word: Vec<String> = std::env::args().skip(1).collect();
    let w = |n: usize| word.get(n).map_or("", String::as_str);
    let result: Result<String, String> = match w(0) {
        "start" => start::run(w(1)),
        "bar" => start::bar(w(1)),
        "link" => link::run(),
        "page" => start::order(&["page", w(1)]),
        o @ ("toggle" | "url" | "night" | "pane" | "merge" | "search" | "split" | "close" | "settings" | "keys") => start::order(&[o]),
        "history" => Ok(history::run()),
        "files" => files::run(w(1), w(2), w(3)),
        "clip" => clip::run(w(1), w(2), w(3), w(4)),
        "ask" => ask::run(w(1), w(2)),
        // The reason of a refusal is an answer: the panel shows it.
        "wifi" => Ok(wifi::run(w(1))),
        "phone" => Ok(phone::run(w(1), w(2), w(3))),
        "battery" => battery::run(Path::new(w(1)), w(2), w(3)),
        "frame" => frame::run(w(1)),
        "stop" => start::stop(w(1)),
        "pack" => pack::run(Path::new(w(1)), Path::new(w(2))),
        _ => Err("vanta start EXTENSION_ID. The other words are at the top of src/main.rs.".into()),
    };
    match result {
        Ok(said) if said.is_empty() => {}
        Ok(said) => println!("{}", said.trim_end()),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1)
        }
    }
}
