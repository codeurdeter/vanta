//! What "Go to…" proposes for the letters that are typed, and the few things it reads by itself: addresses, sums, dates.
use super::guess::{self, Habits, Name, Typed, OTHER, SEARCHED, SLIP};
use super::logic::Item;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub fn plain(t: &str) -> String {
    if t.is_ascii() { t.to_ascii_lowercase() } else { t.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)).collect() }
}
fn after<'a>(t: &'a str, start: &str) -> Option<&'a str> {
    t.get(..start.len()).filter(|s| s.eq_ignore_ascii_case(start)).map(|_| &t[start.len()..])
}
pub fn web(url: &str) -> Option<&str> {
    after(url, "https://").or_else(|| after(url, "http://"))
}
const SEARCH: &str = "https://www.google.com/search?q=";
/// As encodeURIComponent.
pub fn encoded(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn to_url(value: &str) -> String {
    let t = value.trim();
    if t.is_empty() {
        return "chrome://newtab/".into();
    }
    if web(t).is_some() || after(t, "chrome://").is_some() {
        return t.into();
    }
    let (place, path) = t.split_once('/').map_or((t, None), |p| (p.0, Some(p.1)));
    let (host, port) = place.split_once(':').map_or((place, None), |p| (p.0, Some(p.1)));
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let spaced = t.contains(char::is_whitespace);
    let four = host.split('.').count() == 4 && host.split('.').all(|p| p.len() < 4 && number(p));
    if (host.eq_ignore_ascii_case("localhost") || four) && port.is_none_or(number) && !spaced {
        return format!("http://{t}");
    }
    let dotted = place.char_indices().any(|(i, c)| c == '.' && i > 0 && i + 1 < place.len());
    if dotted && !spaced && (path.is_none() || !place.is_empty()) { format!("https://{t}") } else { format!("{SEARCH}{}", encoded(t)) }
}
pub fn short_url(url: &str) -> String {
    match web(url) {
        Some(rest) => {
            let rest = after(rest, "www.").unwrap_or(rest);
            rest.split(['/', '?', '#']).next().unwrap_or("").into()
        }
        None if after(url, "chrome://newtab").is_some() => String::new(),
        None => url.into(),
    }
}
pub fn new_tab(url: &str) -> bool {
    after(url, "chrome://new").is_some()
}
fn decoded(t: &str) -> String {
    let b = t.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match (b[i] == b'%').then(|| t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten() {
            Some(v) => { out.push(v); i += 3 }
            None => { out.push(b[i]); i += 1 }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| t.into())
}
/// The same page, for one asked by a program: the secret of VS Code (tkn) leaves the address once it is open. What must be
/// opened in it (payload) is always asked again.
pub fn same_page(open: &str, asked: &str) -> bool {
    let cut = |u: &str| {
        let rest = web(u)?;
        let rest = rest.split('#').next()?;
        let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = place.split_once('/').unwrap_or((place, ""));
        let mut words: Vec<String> = query.split('&').filter(|p| !p.is_empty() && !p.starts_with("tkn=")).map(decoded).collect();
        words.sort();
        Some((u.len() - rest.len() == 8, host.to_lowercase(), path.trim_start_matches('/').to_string(), words))
    };
    !asked.contains("?payload=") && !asked.contains("&payload=") && cut(open).is_some_and(|o| Some(o) == cut(asked))
}

// ---- The list ----------------------------------------------------------------------------------
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub generic: String,
    pub icon: String,
    pub command: Vec<String>,
    pub terminal: bool,
    pub class: String,
    /// Its other names (in English, in French, of its command), and the words for what it does.
    pub names: Vec<Name>,
    pub about: Vec<Name>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub name: String,
    pub path: String,
    pub place: String,
    pub project: bool,
}
/// A command of the bar. `words` help to find it, `tile` is its short name in the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Action {
    pub id: String,
    pub group: &'static str,
    pub tile: &'static str,
    pub text: String,
    pub words: &'static str,
    pub glyph: &'static str,
    pub on: bool,
    pub power: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    New,
    Talk,
    App(App),
    File(File),
    Sum,
    Web { url: String, search: bool, main: bool },
    Open(Item),
    Do(Action),
    Ask(String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub text: String,
    pub value: String,
    /// What the field shows after the typed letters.
    pub rest: String,
    pub pick: Pick,
}
/// Pages visited in Chrome: host, address, title, how often; and address, title, how often, words to search.
#[derive(Default)]
pub struct Past {
    pub sites: Vec<(String, String, String, f64)>,
    pub pages: Vec<(String, String, f64, String)>,
    /// The words of each site and of its title; the title of the pages that are visited all the time.
    names: Vec<(Vec<Name>, Vec<Name>)>,
    often: Vec<Vec<Name>>,
}
impl Past {
    pub fn new(sites: Vec<(String, String, String, f64)>, pages: Vec<(String, String, f64, String)>) -> Past {
        let names = sites.iter().map(|s| (labels(&s.0), titles(&s.2))).collect();
        let often = pages.iter().take_while(|p| p.2 >= 10.0).take(200).map(|p| titles(&p.1)).collect();
        Past { sites, pages, names, often }
    }
    pub fn read(v: &Value) -> Past {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        Past::new(list("sites").iter().map(|e| (s(&e[0]), s(&e[1]), s(&e[2]), e[3].as_f64().unwrap_or(0.0))).collect(), list("pages").iter().map(|e| (s(&e[0]), s(&e[1]), e[2].as_f64().unwrap_or(0.0), s(&e[3]))).collect())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub text: String,
    pub url: String,
}
/// Answer of Google's completion service: ["letters", ["proposal", …], …, {"google:suggesttype": ["QUERY", …]}]
pub fn hints(text: &str) -> Vec<Hint> {
    let Ok(a) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let kinds = &a[4]["google:suggesttype"];
    a[1].as_array().into_iter().flatten().enumerate().filter_map(|(i, t)| {
        let t = t.as_str()?;
        let h = if kinds[i] == "NAVIGATION" { Hint { text: short_url(t), url: if web(t).is_some() { t.into() } else { String::new() } } } else { Hint { text: t.into(), url: String::new() } };
        (!h.text.is_empty() && h.text.chars().count() < 120).then_some(h)
    }).collect()
}
/// Most used first; before any use, the usual applications of the system, then by name.
pub fn by_use(apps: &mut [App], used: &HashMap<String, i64>, usual: &[String]) {
    let rank = |a: &App| usual.iter().position(|u| *u == a.id).unwrap_or(usual.len());
    apps.sort_by_cached_key(|a| (-used.get(&a.id).copied().unwrap_or(0), rank(a), plain(&a.name)))
}

pub struct Around<'a> {
    pub items: &'a [Item],
    /// Already in order of use, and how often each was opened.
    pub apps: &'a [App],
    pub used: &'a HashMap<String, i64>,
    pub habits: &'a Habits,
    pub now: f64,
    pub actions: &'a [Action],
    pub files: &'a [File],
    pub past: &'a Past,
    pub hints: &'a [Hint],
    pub ask: bool,
    /// The last question to Claude.
    pub talk: &'a str,
}
fn words(t: &str) -> impl Iterator<Item = &str> {
    t.split(|c: char| c.is_whitespace() || c == '-')
}
/// How much a thing is meant, from its name and from its use. `SEARCH_WORTH`: what comes above it is done by Enter rather than a search.
const SEARCH_WORTH: f64 = 0.75;
/// Below this, a thing only reminds of the letters.
const MEANT: f64 = 0.6;
fn worth(fit: f64, use_of: f64, kind: f64) -> f64 {
    let v = fit + 0.05 * (1.0 + use_of.max(0.0)).ln() + kind;
    if fit < MEANT { v.min(SEARCH_WORTH - 0.01) } else { v }
}
/// What was chosen, by a name that stays: a page that is open and the same one in the history are one thing.
pub fn habit(c: &Choice) -> Option<String> {
    let page = |url: &str| match web(url).map(|r| r.split_once('/').map_or("", |p| p.1)) {
        Some("") => format!("@{}", short_url(url)),
        _ => format!("h{url}"),
    };
    match &c.pick {
        Pick::App(_) => Some(c.key.clone()),
        Pick::Do(a) if !a.power => Some(c.key.clone()),
        Pick::File(f) if f.project => Some(c.key.clone()),
        Pick::Web { main: true, search: true, .. } => Some(SEARCHED.into()),
        Pick::Web { url, main: false, search: false } if c.key.starts_with('h') => Some(page(url)),
        Pick::Open(i) if i.tab() && web(&i.url).is_some() => Some(format!("@{}", short_url(&i.url))),
        _ => None,
    }
}
/// The rows that are already shown keep their order: what comes late (proposals of Google, files) goes after them.
pub fn settled(shown: &[Choice], mut next: Vec<Choice>) -> Vec<Choice> {
    let at: HashMap<&str, usize> = shown.iter().enumerate().map(|(n, c)| (&*c.key, n)).collect();
    next.sort_by_key(|c| at.get(&*c.key).copied().unwrap_or(usize::MAX));
    next
}
/// Rows for what is typed. The first one is what Enter does: the thing these letters most likely name, or a search when they name
/// nothing. The search is always one of the first two. Commands of the bar only come first by their whole name, or once they were
/// chosen for the same letters.
pub fn choices(query: &str, a: &Around) -> Vec<Choice> {
    let new = |key: String, text: &str, pick| Choice { key, text: text.into(), value: String::new(), rest: String::new(), pick };
    let app = |p: &App| new(format!("a{}", p.id), &p.name, Pick::App(p.clone()));
    let file = |f: &File| new(format!("f{}", f.path), &f.name, Pick::File(f.clone()));
    let action = |c: &Action| new(format!("c{}", c.id), &c.text, Pick::Do(c.clone()));
    let site = |url: String, search, main| Pick::Web { url, search, main };
    let typed = query.trim();
    let t = Typed::new(typed);
    let q = &*t.text;
    if q.is_empty() {
        let talk = (!a.talk.is_empty()).then(|| new("talk".into(), a.talk, Pick::Talk));
        return [new("new".into(), "New tab", Pick::New)].into_iter().chain(talk).chain(a.apps.iter().map(app)).collect();
    }
    if let Some(total) = sum(query) {
        return vec![Choice { value: total.clone(), ..new("sum".into(), &format!("= {total}"), Pick::Sum) }, new("web".into(), &format!("Search “{typed}”"), site(to_url(query), false, true))];
    }
    // A question mark, before or after, is for Claude; otherwise it comes after the search.
    let question = typed.strip_prefix('?').unwrap_or(typed).trim_start();
    let ask = a.ask.then(|| new("ask".into(), "Ask Claude", Pick::Ask(question.into())));
    if a.ask && typed.starts_with('?') {
        return ask.into_iter().filter(|_| !question.is_empty()).collect();
    }
    let address = to_url(query);
    let search = address.starts_with(SEARCH);
    let long = q.chars().count();
    let main = new("web".into(), &if search { format!("Search “{typed}”") } else { format!("Go to {typed}") }, site(address, search, true));
    // A slip is only one if the word does not exist: one that was read on a page is meant as it is.
    let mut read: Option<bool> = None;
    let mut fit = |n: &Name| {
        let f = guess::fit(&t, n);
        let wrong = (OTHER..=SLIP).contains(&f) && f != 0.7 && f != 0.6;
        if wrong && f > OTHER && *read.get_or_insert_with(|| t.name.words.len() == 1 && a.past.pages.iter().any(|p| p.3.split(|c: char| !c.is_alphanumeric()).any(|w| w == q))) { OTHER } else { f }
    };
    let mut meant: Vec<(f64, Choice)> = Vec::new();
    let mut near: Vec<(f64, Choice)> = Vec::new();
    let mut put = |v: f64, fit: f64, c: Choice| if fit >= OTHER { meant.push((v, c)) } else if fit > 0.0 { near.push((v, c)) };
    // ---- Applications: by name, by the other names they have, by what they are for.
    for p in a.apps {
        let own = fit(&Name::new(&p.name)).max(p.names.iter().map(|n| fit(n) * 0.97).fold(0.0, f64::max));
        let about = || p.about.iter().any(|n| long > 2 && n.words.iter().any(|w| w.starts_with(&*t.name.whole)) && !t.odd);
        let f = if own >= OTHER { own } else if about() { OTHER } else if !t.odd && plain(&format!("{} {}", p.name, p.generic)).contains(q) { 0.3 } else { 0.0 };
        // (a single letter names nothing, except what is opened often)
        let used = a.used.get(&p.id).copied().unwrap_or(0) as f64;
        let f = if long < 2 && used < 2.0 { f.min(0.3) } else { f };
        if f > 0.0 { put(worth(f, used * 8.0, 0.08), f, app(p)) }
    }
    // ---- Projects by the start of their name.
    let paths: Vec<&File> = a.files.iter().filter(|f| plain(&f.name).contains(q)).collect();
    for f in paths.iter().filter(|f| f.project && long > 2) {
        let v = fit(&Name::new(&f.name));
        if v >= 0.95 { put(worth(v, 0.0, 0.0), v, file(f)) }
    }
    // ---- Pages: a site by its address or its title, then those that are often visited.
    let open: Vec<Choice> = a.items.iter().filter(|i| !i.gap()).filter(|i| plain(&format!("{} {}", i.title, i.url)).contains(q) || i.kind == super::logic::Kind::Tab && t.long > 3 && fit(&Name::new(&short_url(&i.url).replace('.', " "))) >= MEANT).map(|i| new(i.key.clone(), &i.title, Pick::Open(i.clone()))).collect();
    // Already open: go there rather than loading it once more.
    let there = |host: &str| open.iter().find(|o| matches!(&o.pick, Pick::Open(i) if i.tab() && short_url(&i.url) == host)).cloned();
    let (known, pages) = visited(&t, search, a.past, &mut fit);
    for (v, f, host, c) in known {
        // The address goes right behind the page: what is open may be far inside the site.
        match there(&host).filter(|_| !host.is_empty()) {
            Some(o) => {
                put(v + 0.001, f, o);
                if !search || f >= 0.93 { put(v, f, c) }
            }
            None => put(v, f, c),
        }
    }
    // ---- Commands.
    let mut orders: Vec<(f64, Choice)> = Vec::new();
    if long > 1 {
        for c in a.actions {
            let f = if t.odd { 0.0 } else { fit(&Name::new(&c.text)).max(if c.tile.is_empty() { 0.0 } else { fit(&Name::new(c.tile)) }) };
            let told = words(&plain(&format!("{} {}", c.text, c.words))).any(|w| w.starts_with(q)) || plain(&c.text).starts_with(q);
            if f == 1.0 && long > 3 && search { orders.push((2.0, action(c))) } else if f >= OTHER || told { orders.push((f.min(0.7), action(c))) }
        }
    }
    orders.sort_by(|a, b| b.0.total_cmp(&a.0));
    let habits = a.habits.parts(&t, a.now);
    let part = |c: &Choice| habit(c).and_then(|h| habits.iter().find(|p| p.0 == h)).map_or(0.0, |p| 1.2 * p.1);
    let by_worth = |list: &mut Vec<(f64, Choice)>| list.sort_by(|a, b| b.0.total_cmp(&a.0));
    meant.iter_mut().for_each(|m| m.0 += part(&m.1));
    by_worth(&mut meant);
    by_worth(&mut near);
    let sent: Vec<(f64, Choice)> = open.into_iter().map(|o| (0.45, o)).chain(orders).chain(near).chain(pages.into_iter().map(|p| (0.4, p))).map(|r| { let more = part(&r.1); (r.0 + more, r.1) }).collect();
    // ---- The first row, the search, Claude, what else is meant, and all that only reminds of it.
    let mark = SEARCH_WORTH + part(&main);
    let asked = typed.ends_with('?') && typed.trim_end_matches('?').trim_end() != "";
    let mut out: Vec<Choice> = Vec::new();
    // (an address is what it is, except the known one it is the start of)
    let sure = |r: &&(f64, Choice)| if search { r.0 > mark } else { !r.1.rest.is_empty() };
    if let Some(best) = meant.iter().chain(&sent).filter(sure).max_by(|a, b| a.0.total_cmp(&b.0).then(std::cmp::Ordering::Greater)) {
        out.push(best.1.clone())
    }
    match ask {
        Some(ask) if search && asked => out.extend([ask, main]),
        Some(ask) if search && long > 2 => out.extend([main, ask]),
        _ => out.push(main),
    }
    out.extend(meant.into_iter().take(6).chain(sent).map(|r| r.1));
    // Those two come from elsewhere, a moment later: last, so that nothing moves when they do.
    if search {
        out.extend(a.hints.iter().filter(|h| plain(&h.text) != q).take(5).map(|h| new(format!("s{}", h.text), &h.text, site(if h.url.is_empty() { format!("{SEARCH}{}", encoded(&h.text)) } else { h.url.clone() }, h.url.is_empty(), false))))
    }
    out.extend(paths.into_iter().map(file));
    // One row for each thing, whatever led to it.
    let mut seen = HashSet::new();
    out.retain(|c| seen.insert(c.key.clone()));
    out
}
fn bare(url: &str) -> &str {
    let rest = web(url).unwrap_or(url);
    rest.strip_prefix("www.").unwrap_or(rest)
}
/// A title often says the page, then the site, or the other way round; and how much is unread.
fn titles(t: &str) -> Vec<Name> {
    let t = t.trim_start();
    let t = t.strip_prefix('(').and_then(|r| r.split_once(')')).filter(|r| r.0.bytes().all(|b| b.is_ascii_digit() || b == b'+')).map_or(t, |r| r.1);
    let parts: Vec<&str> = [" - ", " – ", " — ", " | ", " · ", " : ", ": "].iter().find(|s| t.contains(**s)).map_or(vec![t], |s| t.split(*s).collect());
    let mut out: Vec<Name> = [parts.first(), parts.last()].into_iter().flatten().map(|p| Name::new(p)).filter(|n| !n.whole.is_empty()).collect();
    out.dedup();
    out
}
/// The words of an address, without its end: "docs", "google". The last one is the site itself.
fn labels(host: &str) -> Vec<Name> {
    let all: Vec<&str> = host.split('.').collect();
    let end = if all.len() > 2 && all[all.len() - 2].len() < 4 && all[all.len() - 1].len() < 3 { 2 } else { 1 };
    all[..all.len().saturating_sub(end).max(1)].iter().map(|l| Name::new(l)).collect()
}
type Known = (f64, f64, String, Choice);
/// What is known of these letters (worth, fit, host), then the pages that contain every word.
fn visited(t: &Typed, search: bool, past: &Past, fit: &mut dyn FnMut(&Name) -> f64) -> (Vec<Known>, Vec<Choice>) {
    let q = &*t.text;
    let row = |text: &str, url: &str, value: String, rest: &str| Choice { key: format!("h{url}"), text: text.into(), value, rest: rest.into(), pick: Pick::Web { url: url.into(), search: false, main: false } };
    let (mut known, typed) = (Vec::<Known>::new(), bare(q));
    // (the first page of a site often leads to another address with the same title)
    let twice = |known: &[Known], url: &str, title: &str| known.iter().any(|k| k.3.key[1..] == *url || !title.is_empty() && k.3.text == title && k.2 == short_url(url));
    if !typed.is_empty() {
        for ((host, url, title, score), names) in past.sites.iter().zip(&past.names) {
            // (typed in full, it is an address already)
            if *score < 2.0 || host == typed {
                continue;
            }
            let own = names.0.last().map_or(0.0, |l| if t.odd { 0.0 } else { fit(l) });
            // The address itself, one of its words (web.whatsapp.com), its title, then both together ("google docs").
            let f = if host.starts_with(typed) { 0.95 }
                else if !search || t.long < 2 { 0.0 }
                else {
                    let other = names.0.iter().rev().skip(1).map(|l| fit(l) * 0.9).fold(0.0, f64::max);
                    let title = names.1.iter().map(|n| fit(n)).fold(0.0, f64::max);
                    let title = if title == 1.0 || *score > 6.0 { title * 0.95 } else { 0.0 };
                    let both = t.name.words.len() > 1 && t.name.words.iter().all(|w| names.0.iter().chain(&names.1).any(|n| n.words.iter().any(|n| n.starts_with(&**w))));
                    (own * 0.98).max(other).max(title).max(if both { 0.8 } else { 0.0 })
                };
            if f >= OTHER * 0.9 {
                let rest = if host.starts_with(typed) { &host[typed.len()..] } else { "" };
                known.push((worth(f, *score, 0.0), f.max(OTHER), host.clone(), row(if title.is_empty() { host } else { title }, url, if title.is_empty() { String::new() } else { host.clone() }, rest)))
            }
        }
    }
    // An address being typed goes on with its path.
    if typed.contains('/') {
        if let Some(p) = past.pages.iter().find(|p| p.2 >= 2.0 && bare(&p.0).to_lowercase().starts_with(typed)) {
            let short = bare(&p.0);
            if let Some(rest) = short.get(typed.len()..).filter(|r| !r.is_empty()) {
                known.push((2.0, 1.0, String::new(), row(if p.1.is_empty() { short } else { &p.1 }, &p.0, String::new(), rest)))
            }
        }
    }
    // A page that is opened all the time has a name too.
    if search && t.long > 2 {
        for (p, names) in past.pages.iter().zip(&past.often) {
            let f = names.iter().map(|n| fit(n)).fold(0.0, f64::max) * 0.92;
            if f >= MEANT && !twice(&known, &p.0, &p.1) {
                known.push((worth(f, p.2, 0.0), f, String::new(), row(&p.1, &p.0, short_url(&p.0), "")))
            }
        }
    }
    known.sort_by(|a, b| b.0.total_cmp(&a.0));
    known.truncate(if search { 4 } else { 1 });
    let words: Vec<&str> = q.split_whitespace().collect();
    let (mut pages, mut seen) = (Vec::new(), HashSet::new());
    if q.chars().count() > 1 {
        for (url, title, _, text) in &past.pages {
            if pages.len() >= 6 {
                break;
            }
            let name = if title.is_empty() { url } else { title };
            if twice(&known, url, title) || !words.iter().all(|w| text.contains(w)) || !seen.insert(name) {
                continue;
            }
            pages.push(row(name, url, short_url(url), ""))
        }
    }
    (known, pages)
}

// ---- Sums. Nothing is executed: numbers, + - * / ^ % and brackets are read here ---------------------------------
pub fn sum(text: &str) -> Option<String> {
    let t = text.trim();
    let raw: Vec<char> = t.strip_prefix('=').unwrap_or(t).chars().map(|c| match c { '×' => '*', '÷' => '/', c => c }).collect();
    let digit = |c: Option<&char>| c.is_some_and(char::is_ascii_digit);
    // "3 x 4" and "1,5".
    let mut s: Vec<char> = Vec::new();
    for (i, c) in raw.iter().enumerate() {
        let next = raw[i + 1..].iter().find(|c| !c.is_whitespace());
        let last = s.iter().rev().find(|c| !c.is_whitespace());
        s.push(match c {
            'x' | 'X' if (digit(last) || last == Some(&')')) && (digit(next) || next == Some(&'(')) => '*',
            ',' if i > 0 && digit(raw.get(i - 1)) && digit(raw.get(i + 1)) => '.',
            c => *c,
        })
    }
    if !s.iter().all(|c| c.is_ascii_digit() || c.is_whitespace() || "-+*/^%().".contains(*c)) {
        return None;
    }
    // Dates, telephone numbers and addresses are not sums.
    let whole: String = s.iter().collect::<String>().trim().into();
    let dated = |sep: char| { let p: Vec<&str> = whole.split(sep).collect(); p.len() == 3 && p.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())) && (2..5).contains(&p[0].len()) && (1..3).contains(&p[1].len()) && (2..5).contains(&p[2].len()) };
    if dated('-') || dated('/') {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let (mut i, mut whole) = (0, false);
    while i < s.len() {
        let from = i;
        if s[i].is_whitespace() {
            // Two numbers with only a space between them.
            whole = false;
            i += 1;
            let next = s[i..].iter().find(|c| !c.is_whitespace());
            if digit(next) && parts.last().is_some_and(|p| p.ends_with(|c: char| c.is_ascii_digit())) {
                return None;
            }
            continue;
        }
        if s[i].is_ascii_digit() || s[i] == '.' {
            if whole {
                return None;
            }
            while digit(s.get(i)) { i += 1 }
            if s.get(i) == Some(&'.') && digit(s.get(i + 1)) {
                i += 1;
                while digit(s.get(i)) { i += 1 }
            }
            if i == from {
                return None;
            }
            whole = true
        } else {
            whole = false;
            i += 1
        }
        parts.push(s[from..i].iter().collect())
    }
    let ends = |p: &String| p.ends_with(|c: char| c.is_ascii_digit() || c == ')' || c == '%');
    if !parts.windows(2).any(|w| ends(&w[0]) && "-+*/^%(".contains(&*w[1])) {
        return None;
    }
    let mut r = Reader { parts: &parts, i: 0, ok: true };
    let value = r.level();
    if !r.ok || r.i != parts.len() || !value.is_finite() {
        return None;
    }
    Some(format!("{}", format!("{value:.11e}").parse::<f64>().ok()?))
}
struct Reader<'a> {
    parts: &'a [String],
    i: usize,
    ok: bool,
}
impl Reader<'_> {
    fn now(&self) -> &str {
        self.parts.get(self.i).map_or("", |p| p)
    }
    fn level(&mut self) -> f64 {
        let mut left = self.product().0;
        while let "+" | "-" = self.now() {
            let sign = if self.now() == "-" { -1.0 } else { 1.0 };
            self.i += 1;
            // "200 + 15 %" adds 15 % of 200; elsewhere "15 %" is 0.15.
            let (v, percent) = self.product();
            left += sign * if percent { left * v } else { v }
        }
        left
    }
    fn product(&mut self) -> (f64, bool) {
        let (mut value, mut percent) = self.signed();
        while let "*" | "/" | "(" = self.now() {
            let divide = self.now() == "/";
            if self.now() != "(" {
                self.i += 1
            }
            let next = self.signed().0;
            value = if divide { value / next } else { value * next };
            percent = false
        }
        (value, percent)
    }
    fn signed(&mut self) -> (f64, bool) {
        match self.now() {
            "-" => { self.i += 1; let r = self.signed(); (-r.0, r.1) }
            "+" => { self.i += 1; self.power() }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> (f64, bool) {
        let base = self.atom();
        if self.now() != "^" {
            return base;
        }
        self.i += 1;
        (base.0.powf(self.signed().0), false)
    }
    fn atom(&mut self) -> (f64, bool) {
        let (mut value, mut percent) = (0.0, false);
        if self.now() == "(" {
            self.i += 1;
            value = self.level();
            self.ok &= self.now() == ")";
            self.i += 1
        } else if let Ok(v) = self.now().parse() {
            value = v;
            self.i += 1
        } else {
            self.ok = false
        }
        while self.ok && self.now() == "%" {
            self.i += 1;
            value /= 100.0;
            percent = true
        }
        (value, percent)
    }
}

/// Shortcuts that carry a description in hyprland.lua, as lines for the help page: what it does, and its keys.
pub fn shortcuts(binds: &Value) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String, Vec<String>)> = Vec::new();
    for b in binds.as_array().into_iter().flatten() {
        let Some(text) = b["description"].as_str().filter(|t| !t.is_empty()) else { continue };
        let name = match b["keycode"].as_u64().unwrap_or(0) {
            0 => match b["key"].as_str().unwrap_or("") { "Left" => "←", "Right" => "→", "Up" => "↑", "Down" => "↓", "Return" => "Enter", "space" => "Space", "parenright" => ")", "equal" => "=", "agrave" => "à", "Print" => "PrtSc", "Super_L" => "", k => k },
            n => ["1", "2", "3", "4", "5", "6", "7", "8", "9", "à", ")", "="].get(n as usize - 10.min(n as usize)).copied().unwrap_or(""),
        };
        let mask = b["modmask"].as_u64().unwrap_or(0);
        let mods = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")].iter().filter(|m| mask & m.0 != 0).map(|m| m.1).collect::<Vec<_>>().join(" ");
        match lines.iter_mut().find(|l| l.0 == text) {
            Some(l) => if l.1 == mods { l.2.push(name.into()) },
            None => lines.push((text.into(), mods, vec![name.into()])),
        }
    }
    lines.into_iter().map(|(text, mods, keys)| {
        let keys = if keys.len() > 2 { format!("{}…{}", keys[0], keys[keys.len() - 1]) } else { keys.join(" ") };
        (text, format!("{mods} {keys}").trim().to_string())
    }).collect()
}

// ---- Sound of each application -------------------------------------------------------------------
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stream {
    pub id: u32,
    pub name: String,
    pub app: String,
    pub binary: String,
    pub pid: i64,
    pub volume: f64,
    pub muted: bool,
    pub channels: usize,
}
/// A program that plays, as it says itself (MPRIS).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub bus: String,
    pub identity: String,
    pub entry: String,
    pub title: String,
    pub playing: bool,
    pub control: bool,
    pub next: bool,
    pub previous: bool,
    pub toggle: bool,
    pub seek: bool,
    /// Its own volume, from 0 to 1, when it has one.
    pub volume: Option<f64>,
    /// Seconds; none: a live stream has no end.
    pub length: f64,
    pub position: f64,
    /// When the position was read, in thousandths of a second.
    pub at: f64,
    pub rate: f64,
    pub track: String,
}
fn letters(t: &str) -> String {
    plain(t).split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// "Google Chrome" and "Chrome google-chrome org.mpris.MediaPlayer2.chromium.instance12" are the same one.
pub fn same_app(stream: &str, player: &str) -> bool {
    let b = letters(player);
    letters(stream).split(' ').any(|w| w.len() > 2 && !["google", "mozilla", "the", "media", "player", "audio", "stream", "playback", "exe"].contains(&w) && b.contains(w))
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub key: String,
    pub name: String,
    pub player: Option<Player>,
    pub nodes: Vec<Stream>,
}
/// What each row plays, and what plays without a row of its own. The pages of Chrome have their own players, told by the
/// extension; the sound of Chrome as a whole is only their last resort.
pub fn playing(items: &[Item], players: &[Player], streams: &[Stream], pid: &dyn Fn(&str) -> i64) -> (HashMap<String, Heard>, Vec<Heard>) {
    let names = |n: &Stream| format!("{} {} {}", n.name, n.app, n.binary);
    let browser = |n: &&Stream| { let b = if n.binary.is_empty() { &n.name } else { &n.binary }.to_lowercase(); b.starts_with("chrom") || b.starts_with("google-chrom") };
    let (chrome, own): (Vec<&Stream>, Vec<&Stream>) = streams.iter().partition(browser);
    let chrome: Vec<Stream> = chrome.into_iter().cloned().collect();
    let (mut rows, mut rest, mut used): (HashMap<String, Heard>, Vec<Heard>, HashSet<u32>) = Default::default();
    let mut take = |good: &dyn Fn(&Stream) -> bool, fresh: bool| -> Vec<Stream> {
        let all: Vec<Stream> = own.iter().filter(|n| good(n) && !(fresh && used.contains(&n.id))).map(|n| (*n).clone()).collect();
        used.extend(all.iter().map(|n| n.id));
        all
    };
    for i in items {
        if i.tab() && (i.audible || i.muted || i.sound.is_some()) {
            rows.insert(i.key.clone(), Heard { nodes: chrome.clone(), ..Heard::default() });
        } else if i.kind == super::logic::Kind::Window {
            let p = pid(&i.address);
            let nodes = take(&|n| p > 1 && n.pid == p || same_app(&names(n), &i.app), false);
            if !nodes.is_empty() {
                rows.insert(i.key.clone(), Heard { nodes, ..Heard::default() });
            }
        }
    }
    let loud: Vec<&Item> = items.iter().filter(|i| i.tab() && i.audible).collect();
    for p in players.iter().filter(|p| !p.bus.contains("playerctld")) {
        let web = format!("{} {}", p.entry, p.identity).to_lowercase().contains("chrom");
        let name = [&p.entry, &p.identity].into_iter().find(|n| !n.is_empty()).map_or("?".into(), |n| n.to_lowercase());
        let row = if web { items.iter().find(|i| i.tab() && !p.title.is_empty() && i.title.contains(&p.title)).or(if let [one] = loud[..] { Some(one) } else { None }) } else { items.iter().find(|i| i.kind == super::logic::Kind::Window && i.app.to_lowercase().contains(&name)) };
        match row {
            Some(row) => {
                let h = rows.entry(row.key.clone()).or_insert_with(|| Heard { nodes: if web { chrome.clone() } else { Vec::new() }, ..Heard::default() });
                h.player = Some(p.clone())
            }
            None if !web => rest.push(Heard { key: if p.bus.is_empty() { p.identity.clone() } else { p.bus.clone() }, name: p.identity.clone(), player: Some(p.clone()), nodes: take(&|n| same_app(&names(n), &format!("{} {} {}", p.identity, p.entry, p.bus)), true) }),
            None => {}
        }
    }
    for n in take(&|_| true, true) {
        let name = [&n.app, &n.name].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| "?".into());
        match rest.iter_mut().find(|r| r.player.is_none() && r.key == name) {
            Some(r) => r.nodes.push(n),
            None => rest.push(Heard { key: name.clone(), name, player: None, nodes: vec![n] }),
        }
    }
    (rows, rest)
}

// ---- Claude: one line of JSON for each event -------------------------------------------------------
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    pub id: String,
    pub busy: bool,
    pub failed: bool,
    pub doing: String,
    /// Questions and their answers.
    pub turns: Vec<(String, String)>,
}
impl Talk {
    pub fn hear(&mut self, line: &str) {
        let Ok(e) = serde_json::from_str::<Value>(line) else { return };
        let Some(answer) = self.turns.last_mut().map(|t| &mut t.1) else { return };
        if let Some(id) = e["session_id"].as_str().filter(|i| !i.is_empty()) {
            self.id = id.into()
        }
        let ev = if e["type"] == "stream_event" { &e["event"] } else { &Value::Null };
        if ev["type"] == "content_block_start" && ev["content_block"]["type"].as_str().is_some_and(|t| t.contains("tool_use")) {
            self.doing = "Searching the web…".into();
            answer.clear()
        } else if ev["type"] == "content_block_delta" && ev["delta"]["type"] == "text_delta" {
            answer.push_str(ev["delta"]["text"].as_str().unwrap_or(""))
        } else if e["type"] == "result" {
            self.busy = false;
            self.failed = e["is_error"] == true;
            match e["result"].as_str().filter(|r| !r.is_empty()) {
                Some(r) => *answer = r.into(),
                None if answer.is_empty() => *answer = "No answer.".into(),
                None => {}
            }
        }
    }
}
