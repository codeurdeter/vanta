//! Pages visited in Chrome, best first, as one JSON object: "vanta-service history". The history file is only read, on
//! this computer, and nothing is sent anywhere.
//! {"sites": [[host, address, title, score]], "pages": [[address, title, score, plain words]]}
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

struct Visit {
    url: String,
    title: String,
    visits: i64,
    typed: i64,
    last: i64,
}
struct Site {
    name: String,
    address: String,
    title: String,
    score: f64,
    best: f64,
}

pub fn plain(text: &str) -> String {
    text.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)).collect()
}

fn newest() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(given) = env("VANTA_CHROME_HISTORY") {
        return Some(given);
    }
    let base = env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))?.join("google-chrome");
    std::fs::read_dir(base).ok()?.flatten().map(|d| d.path().join("History")).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f))).max().map(|f| f.1)
}

/// Chrome keeps the file locked while it runs: "immutable" reads it as it is on the disk.
fn read(file: &Path) -> rusqlite::Result<Vec<Visit>> {
    let path: String = file.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let base = Connection::open_with_flags(format!("file:{path}?immutable=1"), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let mut ask = base.prepare("select url, title, visit_count, typed_count, last_visit_time from urls where hidden = 0 and url like 'http%' order by last_visit_time desc limit 8000")?;
    let rows = ask.query_map([], |r| Ok(Visit { url: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default(), visits: r.get(2)?, typed: r.get(3)?, last: r.get(4)? }))?;
    rows.collect()
}

/// Scheme, place (with its port), host, path, question.
fn parts(url: &str) -> Option<(&str, &str, String, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let rest = &rest[..rest.find('#').unwrap_or(rest.len())];
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (place, tail) = rest.split_at(end);
    let (path, question) = tail.split_once('?').unwrap_or((tail, ""));
    let host = place.rsplit('@').next()?;
    let host = if let Some(six) = host.strip_prefix('[') { six.split(']').next()? } else { host.split(':').next()? };
    (!host.is_empty()).then(|| (scheme, place, host.to_lowercase(), path, question))
}

fn google(host: &str) -> bool {
    let at = if host.starts_with("google.") { Some(0) } else { host.rfind(".google.").map(|i| i + 1) };
    at.is_some_and(|i| host.len() > i + 7 && host[i + 7..].bytes().all(|b| b.is_ascii_lowercase() || b == b'.'))
}

fn tenth(v: f64) -> f64 {
    format!("{v:.1}").parse().unwrap_or(v)
}

fn rank(rows: Vec<Visit>, now: f64) -> Value {
    let (mut pages, mut sites, mut place) = (Vec::new(), Vec::<Site>::new(), HashMap::new());
    for v in rows {
        let Some((scheme, netloc, host, path, question)) = parts(&v.url) else { continue };
        if v.url.chars().count() > 400 || google(&host) && ["/search", "/url", "/sorry/index"].contains(&path) {
            continue;
        }
        // Chrome counts microseconds from 1601.
        let days = (now - (v.last as f64 / 1e6 - 11_644_473_600.0)).max(0.0) / 86400.0;
        let score = (v.visits + 4 * v.typed) as f64 * if days < 4.0 { 1.0 } else if days < 15.0 { 0.7 } else if days < 90.0 { 0.4 } else { 0.2 };
        let name = host.strip_prefix("www.").unwrap_or(&host).to_string();
        let words = plain(&format!("{} {name}{path}", v.title));
        let at = *place.entry(name.clone()).or_insert_with(|| {
            sites.push(Site { name, address: format!("{}://{netloc}/", scheme.to_lowercase()), title: String::new(), score: 0.0, best: 0.0 });
            sites.len() - 1
        });
        let (site, front) = (&mut sites[at], path.is_empty() || path == "/");
        site.score += score;
        if !v.title.is_empty() && (score >= site.best || front) {
            site.title.clone_from(&v.title);
            site.best = if front { 1e9 } else { score };
        }
        if question.chars().count() < 160 {
            pages.push((tenth(score), v.url, v.title, words));
        }
    }
    pages.sort_by(|a, b| b.0.total_cmp(&a.0));
    sites.iter_mut().for_each(|s| s.score = tenth(s.score));
    sites.sort_by(|a, b| b.score.total_cmp(&a.score));
    json!({
        "sites": sites.iter().take(1500).map(|s| json!([s.name, s.address, s.title, s.score])).collect::<Vec<_>>(),
        "pages": pages.iter().take(3000).map(|p| json!([p.1, p.2, p.0, p.3])).collect::<Vec<_>>(),
    })
}

pub fn run() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    newest().and_then(|f| read(&f).ok()).map_or_else(|| json!({"sites": [], "pages": []}), |rows| rank(rows, now)).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_best_pages_come_first() {
        let day = |d: f64| ((1e9 - d * 86400.0 + 11_644_473_600.0) * 1e6) as i64;
        let v = |url: &str, title: &str, visits, typed, last| Visit { url: url.into(), title: title.into(), visits, typed, last };
        let r = rank(vec![
            v("https://www.google.com/search?q=x", "x", 9, 9, day(0.0)),
            v("https://www.Example.org:8080/a/b?q=1#z", "Café", 2, 0, day(1.0)),
            v("https://www.example.org:8080/", "Example", 1, 1, day(100.0)),
            v("https://me@mail.google.com/mail/", "Mail", 10, 0, day(20.0)),
        ], 1e9);
        assert_eq!(r["pages"], json!([["https://me@mail.google.com/mail/", "Mail", 4.0, "mail mail.google.com/mail/"], ["https://www.Example.org:8080/a/b?q=1#z", "Café", 2.0, "cafe example.org/a/b"], ["https://www.example.org:8080/", "Example", 1.0, "example example.org/"]]));
        assert_eq!(r["sites"], json!([["mail.google.com", "https://me@mail.google.com/", "Mail", 4.0], ["example.org", "https://www.Example.org:8080/", "Example", 3.0]]));
    }
}
