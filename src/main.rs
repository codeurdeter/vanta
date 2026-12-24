//! A sidebar that makes one workspace out of Chrome and the windows of a Linux desktop. The first word says what to do:
//!   start [EXTENSION_ID]          the bar
//!   toggle | url | search | …     an order to the bar that runs;  page URL: shows this page
//!   files open PATH [project]     what the bar starts beside itself: a file,
//!   clip watch | store | paste ID MODS ADDRESS | forget ID | clear        the clipboard,
//!   ask new [SESSION] | resume SESSION                                    a question to Claude
//!   pack SOURCE FOLDER            the signed extension, for the installer
mod bar;
mod chrome;
mod screen;
mod start;
mod system;
use serde_json::Value;
use std::path::{Path, PathBuf};

type Ears = Box<dyn Fn(Value) + Send + Sync>;
static EARS: std::sync::OnceLock<Ears> = std::sync::OnceLock::new();
/// Who hears the news of the threads beside the bar.
pub fn hear(ears: Ears) {
    let _ = EARS.set(ears);
}
pub fn tell(event: Value) {
    if let Some(ears) = EARS.get() {
        ears(event)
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
        "page" => start::order(&["page", w(1)]),
        o @ ("toggle" | "url" | "night" | "pane" | "merge" | "search" | "split" | "close" | "settings" | "keys") => start::order(&[o]),
        "files" => system::files::run(w(1), w(2), w(3)),
        "clip" => system::clip::run(w(1), w(2), w(3), w(4)),
        "ask" => system::ask::run(w(1), w(2)),
        "pack" => chrome::pack::run(Path::new(w(1)), Path::new(w(2))),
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
