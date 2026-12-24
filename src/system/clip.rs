//! Clipboard history. Contents stay in the session's private memory (XDG_RUNTIME_DIR): nothing is written to disk and
//! everything is gone at logout. One JSON line per entry.
use crate::{env, start::private};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const KEEP: usize = 40;
const TOTAL: u64 = 24 << 20;
const LARGEST: u64 = 8 << 20;

fn entry(name: &str) -> bool {
    name.split_once('.').is_some_and(|(id, kind)| id.len() == 24 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && (kind == "txt" || kind == "png"))
}
/// The entries, newest first, with their size.
fn entries(dir: &Path) -> Vec<(String, u64)> {
    let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| {
        let (name, about) = (f.file_name().into_string().ok().filter(|n| entry(n))?, f.metadata().ok()?);
        Some((about.modified().ok()?, name, about.len()))
    }).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|e| (e.1, e.2)).collect()
}
/// A short text is enough for the list.
fn describe(dir: &Path, name: &str) -> Value {
    if name.ends_with(".png") {
        return json!({"id": name, "image": dir.join(name).to_string_lossy(), "text": "Image"});
    }
    let mut start = Vec::new();
    let _ = std::fs::File::open(dir.join(name)).and_then(|f| f.take(400).read_to_end(&mut start));
    json!({"id": name, "text": String::from_utf8_lossy(&start).replace('\u{fffd}', "").split_whitespace().collect::<Vec<_>>().join(" ")})
}
/// Keeps this content, on top when it was already there; says the new list entry and those that had to go.
fn keep(dir: &Path, data: &[u8], kind: &str) -> std::io::Result<Vec<Value>> {
    let id: String = Sha256::digest(data).iter().take(12).map(|b| format!("{b:02x}")).collect();
    let (name, part) = (format!("{id}.{kind}"), dir.join(format!("part-{}", std::process::id())));
    std::fs::write(&part, data).and_then(|_| std::fs::rename(&part, dir.join(&name))).inspect_err(|_| drop(std::fs::remove_file(&part)))?;
    let (mut said, mut sum) = (vec![describe(dir, &name)], 0);
    for (n, (name, size)) in entries(dir).into_iter().enumerate() {
        sum += size;
        if n >= KEEP || sum > TOTAL {
            std::fs::remove_file(dir.join(&name))?;
            said.push(json!({"forget": name}))
        }
    }
    Ok(said)
}

fn paste_program(args: &[&str], most: u64) -> Option<Vec<u8>> {
    let mut run = Command::new("wl-paste").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut data = Vec::new();
    let read = run.stdout.take()?.take(most).read_to_end(&mut data);
    let _ = run.kill();
    let _ = run.wait();
    read.ok().map(|_| data)
}
/// Called by wl-paste each time something is copied.
fn store(dir: &Path) -> Option<Vec<Value>> {
    if env("CLIPBOARD_STATE").is_some_and(|s| s != "data") {
        return None;
    }
    // Password managers mark what they copy; that and an emptied clipboard are never kept.
    let kinds = String::from_utf8(paste_program(&["--list-types"], 1 << 16)?).ok()?.to_lowercase();
    if kinds.contains("passwordmanagerhint") {
        return None;
    }
    let text = kinds.lines().any(|k| ["text/plain", "utf8_string", "string", "text"].iter().any(|t| k.starts_with(t)));
    if !text && !kinds.lines().any(|k| k == "image/png") {
        return None;
    }
    let data = paste_program(&["--no-newline", "--type", if text { "text" } else { "image/png" }], LARGEST + 1)?;
    if data.is_empty() || data.len() as u64 > LARGEST || text && data.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    keep(dir, &data, if text { "txt" } else { "png" }).ok()
}

fn paste(file: PathBuf, keys: &str, window: &str) -> Result<(), String> {
    let mut copy = Command::new("wl-copy");
    if file.extension().is_some_and(|e| e == "png") {
        copy.args(["--type", "image/png"]);
    }
    let file = std::fs::File::open(file).map_err(|e| e.to_string())?;
    copy.stdin(file).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?;
    if window.is_empty() {
        return Ok(());
    }
    // A window only receives the clipboard once it has the keyboard back from the bar.
    compositor(&format!("eval hl.dispatch(hl.dsp.focus({{window=\"address:{window}\"}}))"))?;
    std::thread::sleep(Duration::from_millis(60));
    compositor(&format!("eval hl.dispatch(hl.dsp.send_shortcut({{mods=\"{keys}\",key=\"V\",window=\"address:{window}\"}}))"))
}
fn compositor(order: &str) -> Result<(), String> {
    let place = format!("{}/hypr/{}/.socket.sock", env("XDG_RUNTIME_DIR").unwrap_or_default(), env("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default());
    let mut line = std::os::unix::net::UnixStream::connect(place).map_err(|e| e.to_string())?;
    let _ = line.set_read_timeout(Some(Duration::from_secs(1)));
    line.write_all(order.as_bytes()).map_err(|e| e.to_string())?;
    let _ = line.read_to_end(&mut Vec::new());
    Ok(())
}

pub fn run(what: &str, id: &str, keys: &str, window: &str) -> Result<String, String> {
    let (memory, screen) = (env("XDG_RUNTIME_DIR").ok_or("No session.")?, env("WAYLAND_DISPLAY").ok_or("No session.")?);
    let dir = Path::new(&memory).join(format!("vanta-clip-{screen}"));
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    private(&dir)?;
    let lines = |all: Vec<Value>| all.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    let list = || lines(entries(&dir).iter().rev().map(|e| describe(&dir, &e.0)).collect());
    let wrong = || Err("clip watch | list | paste ID MODS ADDRESS | forget ID | clear".to_string());
    match what {
        // The list as it is, then each change. Ends with the bar.
        "watch" => {
            println!("{}", list());
            let _ = rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM));
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            Err(Command::new("wl-paste").arg("--watch").arg(me).args(["clip", "store"]).exec().to_string())
        }
        "store" => Ok(lines(store(&dir).unwrap_or_default())),
        "list" => Ok(list()),
        "paste" if entry(id) => {
            let known = window.is_empty() || window.strip_prefix("0x").is_some_and(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_hexdigit()));
            if !known || !keys.bytes().all(|b| b.is_ascii_uppercase() || b == b' ') {
                return wrong();
            }
            paste(dir.join(id), keys, window).map(|_| String::new())
        }
        "forget" if entry(id) => std::fs::remove_file(dir.join(id)).map(|_| String::new()).map_err(|e| e.to_string()),
        "clear" => {
            entries(&dir).iter().for_each(|e| drop(std::fs::remove_file(dir.join(&e.0))));
            Command::new("wl-copy").arg("--clear").status().map(|_| String::new()).map_err(|e| e.to_string())
        }
        _ => wrong(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_same_thing_is_kept_once_and_the_oldest_go() {
        let dir = std::env::temp_dir().join(format!("vanta-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = keep(&dir, b"  one\n two\xc3", "txt").unwrap();
        assert_eq!(first[0]["text"], "one two");
        for n in 0..KEEP {
            std::thread::sleep(Duration::from_millis(5));
            assert_eq!(keep(&dir, format!("text {n}").as_bytes(), "txt").unwrap().len(), if n == KEEP - 1 { 2 } else { 1 });
        }
        assert!(!entries(&dir).iter().any(|e| e.0 == first[0]["id"].as_str().unwrap()));
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(keep(&dir, b"text 0", "txt").unwrap().len(), 1);
        assert_eq!((entries(&dir).len(), describe(&dir, &entries(&dir)[0].0)["text"].as_str()), (KEEP, Some("text 0")));
        assert!(entry(&entries(&dir)[0].0) && !entry("../../etc/passwd") && !entry("0123.txt"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
