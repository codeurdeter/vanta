//! The rules of the bar: where windows, rows and pages go. Nothing is drawn or asked here, so all of it can be tested.
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

// ---- What the compositor and Chrome say ----------------------------------------------------
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub address: String,
    pub class: String,
    pub first: String,
    pub first_title: String,
    pub stable: String,
    pub title: String,
    pub view: i64,
    pub view_name: String,
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub floating: bool,
    pub pinned: bool,
    pub mapped: bool,
    pub hidden: bool,
    pub x11: bool,
    pub full: i64,
    pub full_client: i64,
    /// 0 for the one that has the keyboard, then the ones before it; negative: never had it.
    pub focus: i64,
    pub tags: Vec<String>,
    pub pid: i64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub volume: f64,
    pub muted: bool,
    pub playing: Option<bool>,
    pub time: f64,
    pub duration: f64,
    pub rate: f64,
    /// When `time` was read, in thousandths of a second.
    pub at: f64,
    pub steps: bool,
    pub video: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub id: i64,
    pub window: i64,
    pub index: i64,
    pub title: String,
    pub url: String,
    pub icon: std::rc::Rc<str>,
    pub audible: bool,
    pub muted: bool,
    pub discarded: bool,
    /// The one its window shows, and the one Chrome calls active.
    pub pane: bool,
    pub active: bool,
    pub loading: bool,
    pub popup: bool,
    pub sound: Option<Sound>,
    /// A video or a game on the full screen of its page: its shape, or 0 when that is not sure.
    pub fill: Option<f64>,
}
fn word(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
fn yes(v: &Value, k: &str) -> bool {
    match &v[k] {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        _ => false,
    }
}
fn pair(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]
}
impl Win {
    pub fn read(v: &Value) -> Win {
        let n = |k: &str, usual: i64| v[k].as_i64().unwrap_or(usual);
        Win {
            address: word(v, "address"),
            class: word(v, "class"),
            first: word(v, "initialClass"),
            first_title: word(v, "initialTitle"),
            stable: match &v["stableId"] {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                o => o.to_string(),
            },
            title: word(v, "title"),
            view: v["workspace"]["id"].as_i64().unwrap_or(0),
            view_name: word(&v["workspace"], "name"),
            at: pair(&v["at"]),
            size: pair(&v["size"]),
            floating: yes(v, "floating"),
            pinned: yes(v, "pinned"),
            mapped: v["mapped"] != false,
            hidden: yes(v, "hidden"),
            x11: yes(v, "xwayland"),
            full: n("fullscreen", 0),
            full_client: n("fullscreenClient", 0),
            focus: n("focusHistoryID", -1),
            tags: v["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            pid: n("pid", 0),
        }
    }
    pub fn away(&self) -> bool {
        self.view_name.starts_with("special")
    }
    pub fn tagged(&self, name: &str) -> bool {
        self.tags.iter().any(|t| t.strip_suffix('*').unwrap_or(t) == name)
    }
    /// A page floating above the others carries this mark. Windows that float by themselves (passwords, file choices,
    /// sign-in pages, video) get it too, with a second one: they never belong to the list of tabs.
    pub fn hovering(&self) -> bool {
        self.tagged("hover")
    }
    /// Over the bar by hand: pinned only to be drawn above the pages of the bar, which are. The others that are pinned stay
    /// in front of every page.
    pub fn over(&self) -> bool {
        self.tagged("over")
    }
    pub fn fixed(&self) -> bool {
        self.pinned && !self.over()
    }
    pub fn born(&self) -> bool {
        self.tagged("born")
    }
    /// A page put at the bottom of the bar: a window that stays on the screen, whatever the view.
    pub fn docked(&self) -> bool {
        self.tagged("low")
    }
    /// Windows without tabs are named after the extension that made them: ours are pages like the others.
    pub fn small(&self) -> bool {
        OWN.with_borrow(|own| !own.is_empty() && self.class.strip_prefix("chrome-").and_then(|c| c.strip_prefix(own.as_str())).is_some_and(|c| c.starts_with('-')))
    }
    pub fn browser(&self) -> bool {
        ["google-chrome", "google-chrome-stable"].contains(&&*self.class.to_ascii_lowercase())
    }
    pub fn chrome(&self) -> bool {
        (self.browser() || self.small()) && (!self.floating || self.hovering() || self.docked()) && !self.born()
    }
    /// Pages and terminals follow the width they are given. A game, a video player or a picture only gets smaller.
    pub fn bends(&self) -> bool {
        !self.x11 && (self.chrome() || ["foot", "footclient"].contains(&&*self.class.to_ascii_lowercase()))
    }
    /// The compositor gives the address of a closed window to the next one: not enough to tell them apart.
    pub fn identity(&self) -> String {
        format!("{}/{}", self.address, if self.stable.is_empty() { &self.first } else { &self.stable })
    }
    fn titled(&self, title: &str) -> bool {
        !title.is_empty() && (self.title == title || self.title.strip_prefix(title).is_some_and(|r| r.starts_with(" - ")))
    }
    fn end(&self, k: usize) -> f64 {
        self.at[k] + self.size[k]
    }
    pub fn within(&self, x: f64, y: f64, margin: f64, head: f64) -> bool {
        x >= self.at[0] - margin && y >= self.at[1] - head && x < self.end(0) + margin && y < self.end(1) + margin
    }
}
impl Tab {
    pub fn read(v: &Value) -> Tab {
        let sound = v["sound"].as_object().map(|_| {
            let (s, n) = (&v["sound"], |k: &str, usual: f64| v["sound"][k].as_f64().unwrap_or(usual));
            Sound { volume: n("volume", 0.0), muted: yes(s, "muted"), playing: s["playing"].as_bool(), time: n("time", 0.0), duration: n("duration", 0.0), rate: n("rate", 1.0), at: n("at", 0.0), steps: yes(s, "steps"), video: yes(s, "video") }
        });
        let fill = v["fill"].as_object().map(|_| if yes(&v["fill"], "loose") { 0.0 } else { v["fill"]["shape"].as_f64().unwrap_or(1.0).clamp(0.2, 5.0) });
        Tab {
            id: v["id"].as_i64().unwrap_or(0),
            window: v["windowId"].as_i64().unwrap_or(0),
            index: v["index"].as_i64().unwrap_or(0),
            title: word(v, "title"),
            url: word(v, "url"),
            icon: v["favIconUrl"].as_str().unwrap_or("").into(),
            audible: yes(v, "audible"),
            muted: yes(v, "muted"),
            discarded: yes(v, "discarded"),
            pane: yes(v, "paneActive"),
            active: yes(v, "active"),
            loading: yes(v, "loading"),
            popup: yes(v, "popup"),
            sound,
            fill,
        }
    }
}
thread_local!(static OWN: RefCell<String> = const { RefCell::new(String::new()) });
pub fn set_own(id: &str) {
    OWN.with_borrow_mut(|own| if own != id { *own = id.into() })
}

/// Small windows opened by a page (sign-in, payment), as told by the extension.
pub fn popups<'a>(told: &[Tab], clients: &'a [Win], map: &HashMap<i64, String>) -> Vec<&'a Win> {
    clients.iter().filter(|c| c.chrome() && !c.floating && c.mapped && !map.values().any(|a| *a == c.address) && told.iter().any(|t| c.titled(&t.title))).collect()
}
/// Floating windows without the mark yet. Menus of old applications are windows too: small, or without a name.
pub fn arrival(c: &Win) -> bool {
    c.floating && !c.hovering() && !c.docked() && c.mapped && !c.hidden && c.size[0] >= 160.0 && c.size[1] >= 80.0 && !(c.x11 && c.title.is_empty())
}
pub fn focused(clients: &[Win]) -> Option<&Win> {
    clients.iter().filter(|c| c.mapped && c.focus >= 0).min_by_key(|c| c.focus)
}

/// Which compositor window shows which Chrome window: by title, then by elimination.
/// Known pairs are kept, because titles reach both sides at slightly different times.
pub fn map_windows(tabs: &[Tab], clients: &[Win], previous: &HashMap<i64, String>) -> HashMap<i64, String> {
    let chrome: Vec<&Win> = clients.iter().filter(|c| c.chrome()).collect();
    let mut ids: Vec<i64> = Vec::new();
    for t in tabs {
        if !ids.contains(&t.window) {
            ids.push(t.window)
        }
    }
    let title = |id: i64| tabs.iter().find(|t| t.window == id && t.pane).map_or("", |t| &t.title);
    let mut map: HashMap<i64, String> = HashMap::new();
    for id in &ids {
        if let Some(a) = previous.get(id).filter(|a| chrome.iter().any(|c| c.address == **a)) {
            if !map.values().any(|m| m == a) {
                map.insert(*id, a.clone());
            }
        }
    }
    for id in &ids {
        let mut matches = chrome.iter().filter(|c| c.titled(title(*id)));
        let (Some(one), None) = (matches.next(), matches.next()) else { continue };
        if map.get(id) == Some(&one.address) {
            continue;
        }
        // A wrong earlier guess gives way to an exact title.
        if let Some(holder) = ids.iter().find(|o| map.get(o) == Some(&one.address)) {
            if one.titled(title(*holder)) {
                continue;
            }
            map.remove(holder);
        }
        map.insert(*id, one.address.clone());
    }
    // Several windows with the same title: the one Chrome calls active is the one that had the focus last.
    let last = chrome.iter().filter(|c| c.mapped && c.focus >= 0).min_by_key(|c| c.focus);
    if let (Some(now), Some(last)) = (tabs.iter().find(|t| t.active), last) {
        if !map.contains_key(&now.window) && !map.values().any(|a| *a == last.address) && last.titled(&now.title) {
            map.insert(now.window, last.address.clone());
        }
    }
    let (ids, free): (Vec<_>, Vec<_>) = (ids.iter().filter(|i| !map.contains_key(i)).collect(), chrome.iter().filter(|c| !map.values().any(|a| *a == c.address)).collect());
    if let ([id], [one]) = (&ids[..], &free[..]) {
        map.insert(**id, one.address.clone());
    }
    map
}

// ---- Rows ----------------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Tab,
    Window,
    /// A place left empty on purpose.
    Gap,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Block {
    #[default]
    Alone,
    First,
    Middle,
    Last,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub key: String,
    pub kind: Kind,
    pub id: i64,
    pub window: i64,
    pub address: String,
    pub title: String,
    pub url: String,
    pub icon: std::rc::Rc<str>,
    pub app: String,
    pub audible: bool,
    pub muted: bool,
    pub discarded: bool,
    pub sound: Option<Sound>,
    pub pane: bool,
    pub hover: bool,
    pub kept: bool,
    pub born: bool,
    pub shown: bool,
    pub active: bool,
    /// The view it shares with others.
    pub view: Option<i64>,
    pub block: Block,
    // What the bar adds.
    pub locked: bool,
    pub low: f64,
    pub low_wide: f64,
    pub front: bool,
    pub deck: bool,
    pub place: usize,
}
impl Item {
    pub fn tab(&self) -> bool {
        self.kind == Kind::Tab
    }
    pub fn gap(&self) -> bool {
        self.kind == Kind::Gap
    }
    pub fn free(&self) -> bool {
        self.low == 0.0 && !self.hover
    }
    /// Pages shown together are one block of the list.
    pub fn block_of(&self) -> Option<i64> {
        if self.block != Block::Alone && self.low == 0.0 { self.view } else { None }
    }
}
pub fn is_gap(key: &str) -> bool {
    key.starts_with("gap")
}

/// The rows. Tabs shown together with something else form one block, in the order of the list: the screen follows it.
pub fn build_items(tabs: &[Tab], clients: &[Win], map: &HashMap<i64, String>, order: &[String]) -> Vec<Item> {
    let now = focused(clients);
    let view = now.map(|w| w.view);
    let mut panes: HashMap<i64, usize> = HashMap::new();
    let by: HashMap<&str, &Win> = clients.iter().map(|c| (&*c.address, c)).collect();
    for c in clients.iter().filter(|c| !c.floating) {
        *panes.entry(c.view).or_default() += 1
    }
    let many = |v: i64| panes.get(&v).copied().unwrap_or(0) > 1;
    let mut natural: Vec<&Tab> = tabs.iter().collect();
    natural.sort_by_key(|t| (t.window, t.index));
    let mut items: Vec<Item> = natural.iter().map(|t| {
        let w = map.get(&t.window).and_then(|a| by.get(&**a));
        let (shown, hover) = (w.is_some() && t.pane, w.is_some_and(|w| w.hovering()));
        Item {
            key: format!("t{}", t.id), kind: Kind::Tab, id: t.id, window: t.window,
            address: w.map_or(String::new(), |w| w.address.clone()),
            title: if t.title.is_empty() { "New tab".into() } else { t.title.clone() },
            url: t.url.clone(), icon: t.icon.clone(), audible: t.audible, muted: t.muted, sound: t.sound.clone(), discarded: t.discarded, pane: t.pane,
            hover, kept: hover && w.unwrap().fixed(),
            view: w.filter(|w| shown && !hover && many(w.view)).map(|w| w.view),
            shown: shown && w.is_some_and(|w| Some(w.view) == view || (hover || w.docked()) && w.pinned),
            active: shown && now.is_some_and(|n| n.address == w.unwrap().address),
            ..Item::default()
        }
    }).collect();
    // Chrome popups are not normal browser windows; list them so they can be reached and closed.
    let known = tabs.iter().map(|t| t.window).collect::<HashSet<_>>().len() == map.len();
    for c in clients {
        if c.chrome() && (!known || map.values().any(|a| *a == c.address) || tabs.is_empty()) {
            continue;
        }
        let title = [&c.title, &c.class].into_iter().find(|t| !t.is_empty()).map_or("?", |t| t);
        items.push(Item {
            key: format!("w{}", c.address), kind: Kind::Window, address: c.address.clone(), app: c.class.clone(), title: title.into(),
            hover: c.hovering(), born: c.born(), kept: c.hovering() && c.fixed(),
            view: (!c.floating && many(c.view)).then_some(c.view),
            shown: Some(c.view) == view || (c.hovering() || c.docked()) && c.pinned, active: now.is_some_and(|n| n.address == c.address),
            ..Item::default()
        })
    }
    items.extend(order.iter().filter(|k| is_gap(k)).map(|k| Item { key: k.clone(), kind: Kind::Gap, ..Item::default() }));
    let rank: HashMap<&str, usize> = order.iter().enumerate().map(|(i, k)| (&**k, i)).collect();
    let mut sorted: Vec<(usize, Item)> = items.into_iter().enumerate().map(|(i, it)| (rank.get(&*it.key).copied().unwrap_or(order.len() + i), it)).collect();
    sorted.sort_by_key(|e| e.0);
    let mut left: Vec<Option<Item>> = sorted.into_iter().map(|e| Some(e.1)).collect();
    let mut out = Vec::with_capacity(left.len());
    for n in 0..left.len() {
        let Some(it) = left[n].take() else { continue };
        let Some(v) = it.view else {
            out.push(it);
            continue;
        };
        let start = out.len();
        out.push(it);
        for o in left[n + 1..].iter_mut() {
            if o.as_ref().is_some_and(|o| o.view == Some(v)) {
                out.push(o.take().unwrap())
            }
        }
        let end = out.len() - 1;
        if end > start {
            for (i, o) in out[start..].iter_mut().enumerate() {
                o.block = if i == 0 { Block::First } else if start + i == end { Block::Last } else { Block::Middle }
            }
        }
    }
    out
}

/// Where a row is, and what it unfolds under it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    /// It is in the left one of two columns: a line on its right.
    pub cut: bool,
    /// Its group goes on under it.
    pub down: bool,
    pub extra: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lay {
    pub rows: HashMap<String, Row>,
    pub height: f64,
    pub count: usize,
    /// Where the page of the bar starts, and its height.
    pub page: f64,
    pub tall: f64,
}
/// Rows in one column, or in two that are filled from left to right, always the one with fewer rows. Pages shown together are
/// one block, in one column. What a row unfolds (its choices, its controls) is under it and as wide as it is; it is not
/// counted, so that unfolding never sends a row to the other column. Everything in whole pixels.
pub fn lines(items: &[&Item], two: bool, width: f64, row: f64, extra: &dyn Fn(&Item) -> f64) -> Lay {
    let (mut rows, half, mut y, mut count) = (HashMap::new(), (width / 2.0).round(), [0.0f64; 2], [0; 2]);
    let two = two && items.len() > 1;
    let mut n = 0;
    while n < items.len() {
        let c = (two && count[1] < count[0]) as usize;
        let block = items[n].block_of();
        loop {
            let i = items[n];
            n += 1;
            let down = block.is_some() && n < items.len() && items[n].block_of() == block;
            let r = Row { x: if c == 1 { half } else { 0.0 }, y: y[c], w: if !two { width } else if c == 1 { width - half } else { half }, cut: two && c == 0, down, extra: extra(i) };
            y[c] += row + r.extra;
            count[c] += 1;
            rows.insert(i.key.clone(), r);
            if !down {
                break;
            }
        }
    }
    Lay { rows, height: y[0].max(y[1]), count: count[0].max(count[1]), page: 0.0, tall: 0.0 }
}
/// The stack of the bar: its rows as in the list, then the one page that is shown, under them all. `top`: what separates it
/// from the list. With two columns, a last row that is alone on its line takes all of it.
pub fn stack(items: &[&Item], two: bool, width: f64, row: f64, extra: &dyn Fn(&Item) -> f64, tall: f64, top: f64) -> Lay {
    let mut lay = lines(items, two, width, row, extra);
    let Some(last) = items.last() else { return lay };
    let r = lay.rows[&last.key].clone();
    if r.cut && r.y + row + r.extra >= lay.height && items.iter().all(|i| i.key == last.key || lay.rows[&i.key].y < r.y) {
        let r = lay.rows.get_mut(&last.key).unwrap();
        (r.w, r.cut) = (width, false)
    }
    lay.rows.values_mut().for_each(|r| r.y += top);
    lay.page = top + lay.height;
    lay.tall = tall;
    lay.height = lay.page + tall;
    lay
}
/// The row under a point, and how far down it is in it.
pub fn under(lay: &Lay, items: &[&Item], width: f64, row: f64, x: f64, y: f64) -> Option<(usize, f64)> {
    let x = x.min(width - 1.0).max(0.0);
    let n = items.iter().position(|i| lay.rows.get(&i.key).is_some_and(|r| y >= r.y && y < r.y + row + r.extra && x >= r.x && x < r.x + r.w));
    if let Some(n) = n {
        let r = &lay.rows[&items[n].key];
        return Some((n, (y - r.y) / (row + r.extra)));
    }
    (lay.tall > 0.0 && !items.is_empty() && y >= lay.page && y < lay.page + lay.tall).then(|| (items.len() - 1, 1.0))
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Landing {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
}
/// With two columns a row that is dropped takes the place under the pointer: which one, and before which row of the list.
pub fn landing(items: &[&Item], key: &str, width: f64, row: f64, extra: &dyn Fn(&Item) -> f64, x: f64, y: f64) -> Landing {
    let rest: Vec<&Item> = items.iter().filter(|i| i.key != key).copied().collect();
    let half = (width / 2.0).round();
    let side = (x >= half) as usize;
    let (mut top, mut count, mut best) = ([0.0f64; 2], [0; 2], (f64::INFINITY, Landing::default()));
    let mut offer = |index: usize, top: &[f64; 2], count: &[i32; 2]| {
        let c = (count[1] < count[0]) as usize;
        let far = if c == side { 0.0 } else { 1e6 } + (top[c] + row / 2.0 - y).abs();
        if far < best.0 {
            best = (far, Landing { index, x: if c == 1 { half } else { 0.0 }, y: top[c], w: if c == 1 { width - half } else { half } })
        }
        c
    };
    let mut n = 0;
    while n < rest.len() {
        let c = offer(items.iter().position(|i| i.key == rest[n].key).unwrap(), &top, &count);
        let block = rest[n].block_of();
        loop {
            top[c] += row + extra(rest[n]);
            count[c] += 1;
            n += 1;
            if n >= rest.len() || block.is_none() || rest[n].block_of() != block {
                break;
            }
        }
    }
    offer(items.len(), &top, &count);
    best.1
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Firm {
    /// An ordinary page, a video or a game with a shape of its own, a height set by hand.
    Loose,
    Shape,
    Hand,
}
/// Height of the page of the bar, in a room shared with the list. An ordinary page gives way first, so that five lines of the
/// list stay (four with two tabs on each); a video or a game only down to three lines (two), at the price of black around
/// it; at last what was set by hand. Nothing goes under its `least`, except when there really is no room.
pub fn height(want: f64, least: f64, kind: Firm, room: f64, rows: usize, row: f64, two: bool) -> f64 {
    let mut h = want.max(least);
    let mut give = |able: bool, lines: usize, least: f64| {
        if able {
            h = h.min((room - lines.min(rows) as f64 * row).max(least))
        }
    };
    give(kind == Firm::Loose, if two { 4 } else { 5 }, least.max(want.min(90.0)));
    give(kind == Firm::Shape, if two { 2 } else { 3 }, least);
    give(true, 1, least);
    give(true, 0, 0.0);
    h
}

// ---- Places: a row keeps the number it was given, the places before it may be empty --------
/// The keys with enough empty places to have one at `index`.
pub fn padded(keys: &[String], index: usize, mut name: impl FnMut() -> String) -> Vec<String> {
    let mut next = keys.to_vec();
    while next.len() <= index {
        next.push(name())
    }
    next
}
/// `key` goes to an empty place and leaves one behind.
pub fn swapped(keys: &[String], key: &str, index: usize) -> Vec<String> {
    let mut next = keys.to_vec();
    if let Some(from) = keys.iter().position(|k| k == key).filter(|f| *f != index && keys.get(index).is_some_and(|k| is_gap(k))) {
        next.swap(from, index)
    }
    next
}
/// How many empty places at the end nobody is looking at.
pub fn trailing(items: &[Item], kept: &str) -> usize {
    items.iter().rev().take_while(|i| i.gap() && i.key != kept).count()
}
pub fn moved(keys: &[String], key: &str, index: usize) -> Vec<String> {
    let mut next = keys.to_vec();
    if let Some(from) = keys.iter().position(|k| k == key) {
        let one = next.remove(from);
        next.insert((if from < index { index - 1 } else { index }).min(next.len()), one)
    }
    next
}
/// These rows together and in this order, where the first of them that stays (not `arriving`) was.
pub fn gathered(keys: &[String], group: &[String], arriving: &str) -> Vec<String> {
    let start = group.iter().filter(|k| !(*k == arriving && group.len() > 1)).filter_map(|k| keys.iter().position(|o| o == k)).min().unwrap_or(keys.len());
    let free = |k: &&String| !group.contains(k);
    keys[..start].iter().filter(free).chain(group).chain(keys[start..].iter().filter(free)).cloned().collect()
}
/// Position of a tab among the tabs of its own Chrome window, following the order of the list.
pub fn tab_index(items: &[Item], keys: &[String], item: &Item) -> i64 {
    let same: HashSet<&str> = items.iter().filter(|i| i.tab() && i.window == item.window).map(|i| &*i.key).collect();
    keys.iter().filter(|k| same.contains(&***k)).position(|k| *k == item.key).map_or(-1, |n| n as i64)
}
/// A page where someone writes to the owner: with the keyboard, it would say that they are there and that they have read.
pub fn talks(url: &str, title: &str) -> bool {
    const PLACES: [&str; 22] = ["whatsapp.com", "messenger.com", "facebook.com", "instagram.com", "discord.com", "slack.com", "telegram.org", "teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "chat.google.com", "messages.google.com", "mail.google.com", "outlook.live.com", "outlook.office.com", "linkedin.com", "x.com", "twitter.com", "snapchat.com", "element.io", "reddit.com", "skype.com"];
    let host = url.split_once("://").map_or("", |u| u.1).split(['/', '?', '#', ':']).next().unwrap_or("").to_ascii_lowercase();
    let unread = title.strip_prefix('(').is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit())) || title.starts_with(['•', '*', '!', '●']);
    unread || host.is_empty() || PLACES.iter().any(|p| host.strip_suffix(p).is_some_and(|h| h.is_empty() || h.ends_with('.')))
}
/// Alt+Tab: the row on the screen (empty: none of them), then the others from the last one seen, then those never seen.
pub fn last_seen(now: &str, seen: &[String], rows: &[String]) -> Vec<String> {
    let old = seen.iter().filter(|k| rows.contains(k));
    let new = rows.iter().filter(|k| !seen.contains(k));
    [now.to_string()].into_iter().chain(old.chain(new).filter(|k| *k != now).cloned()).collect()
}
/// Row reached from `key` by going `by` rows down (or up), around the ends.
pub fn neighbour<'a>(items: &[&'a Item], key: &str, by: i64) -> Option<&'a Item> {
    let n = items.len() as i64;
    let at = items.iter().position(|i| i.key == key);
    items.get(at.map_or(0, |a| (a as i64 + by + n).rem_euclid(n.max(1)) as usize)).copied()
}
/// Order after moving a row one place, together with the rows shown beside it.
pub fn shifted(items: &[Item], key: &str, by: i64) -> Vec<String> {
    let keys: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
    let Some(at) = items.iter().position(|i| i.key == key) else { return keys };
    let block = |n: usize| {
        let with = |i: usize| i == n || items[n].view.is_some() && items[i].view == items[n].view;
        let (mut a, mut b) = (n, n);
        while a > 0 && with(a - 1) {
            a -= 1
        }
        while b + 1 < items.len() && with(b + 1) {
            b += 1
        }
        (a, b)
    };
    let (first, last) = block(at);
    if by < 0 && first == 0 || by >= 0 && last + 1 == items.len() {
        return keys;
    }
    // The neighbour may be a side-by-side block as well: pass all of it.
    let (from, to) = block(if by < 0 { first - 1 } else { last + 1 });
    let (a, b, c) = if by < 0 { (from, first, last + 1) } else { (first, from, to + 1) };
    [&keys[..a], &keys[b..c], &keys[a..b], &keys[c..]].concat()
}

// ---- Pages shown together --------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}
impl Side {
    pub fn name(self) -> &'static str {
        ["left", "right", "up", "down"][self as usize]
    }
    pub fn read(s: &str) -> Option<Side> {
        [Side::Left, Side::Right, Side::Up, Side::Down].into_iter().find(|d| d.name() == s)
    }
    /// The first page is on the right or under the others.
    pub fn far(self) -> bool {
        matches!(self, Side::Right | Side::Down)
    }
    pub fn upright(self) -> bool {
        matches!(self, Side::Up | Side::Down)
    }
}
pub type Turned = HashMap<i64, bool>;
/// A part of a drawing of the screen, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub mine: bool,
    pub bar: bool,
}
const fn part(x: f64, y: f64, w: f64, h: f64, mine: bool, bar: bool) -> Part {
    Part { x, y, w, h, mine, bar }
}
const BAR: Part = part(0.0, 0.0, 0.2, 1.0, false, true);
/// The places a page can have, drawn. The bar is in every drawing, always as wide: one sees what is left for the pages. What
/// floats is in the middle of the screen, over the bar too. The four sides depend on who is there: see `sided`.
pub const ALONE: [Part; 2] = [BAR, part(0.2, 0.0, 0.8, 1.0, true, false)];
pub const FLOAT: [Part; 3] = [BAR, part(0.2, 0.0, 0.8, 1.0, false, false), part(0.14, 0.24, 0.72, 0.52, true, false)];
pub const IN_BAR: [Part; 3] = [part(0.0, 0.0, 0.2, 0.4, false, true), part(0.2, 0.0, 0.8, 1.0, false, false), part(0.0, 0.4, 0.2, 0.6, true, false)];
/// The rule of the pages shown together: one page takes a side of the screen, the others share the rest. From four on there
/// are two columns, and a page only chooses its column. Drawn for `count` pages, this one included.
pub fn sided(side: Side, count: usize) -> Vec<Part> {
    let mut parts = vec![BAR];
    let mut put = |along: f64, over: f64, a: f64, o: f64, mine: bool| {
        parts.push(if side.upright() { part(0.2 + over * 0.8, along, o * 0.8, a, mine, false) } else { part(0.2 + along * 0.8, over, a * 0.8, o, mine, false) })
    };
    if count > 3 {
        let left = count / 2;
        for (from, n, s) in [(0.0, left, Side::Left), (0.5, count - left, Side::Right)] {
            (0..n).for_each(|i| put(from, i as f64 / n as f64, 0.5, 1.0 / n as f64, side == s && i == 0))
        }
    } else {
        let (own, rest, others) = (if side.far() { 0.5 } else { 0.0 }, if side.far() { 0.0 } else { 0.5 }, count - 1);
        put(own, 0.0, 0.5, 1.0, true);
        (0..others).for_each(|i| put(rest, i as f64 / others as f64, 0.5, 1.0 / others as f64, false))
    }
    parts
}
/// Where a row is on the screen, drawn the same way, for a page shown together with others and for one that floats.
pub fn sketch(item: &Item, clients: &[Win]) -> Vec<Part> {
    if item.low > 0.0 {
        return Vec::new();
    }
    if item.hover {
        return FLOAT.to_vec();
    }
    let Some(view) = item.view else { return Vec::new() };
    let mut panes = panes_of(clients, view);
    if panes.len() < 2 {
        return Vec::new();
    }
    let ([x, y], [w, h]) = around(&panes);
    panes.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]).then(a.at[1].total_cmp(&b.at[1])));
    let round = |v: f64| (v * 50.0).round() / 50.0;
    [BAR].into_iter().chain(panes.iter().map(|c| part(round(0.2 + (c.at[0] - x) / w * 0.8), round((c.at[1] - y) / h), round(c.size[0] / w * 0.8), round(c.size[1] / h), c.address == item.address, false))).collect()
}
/// The same in whole points of a map of `w` by `h`, with `gap` between the parts: x, y, width, height.
pub fn drawn(p: &Part, w: f64, h: f64, gap: f64) -> [f64; 4] {
    let (x, y) = ((p.x * (w + gap)).round(), (p.y * (h + gap)).round());
    [x, y, (((p.x + p.w) * (w + gap)).round() - gap - x).max(1.0), (((p.y + p.h) * (h + gap)).round() - gap - y).max(1.0)]
}

fn reading(a: &&Win, b: &&Win) -> std::cmp::Ordering {
    a.at[1].total_cmp(&b.at[1]).then(a.at[0].total_cmp(&b.at[0]))
}
fn across(a: &&Win, b: &&Win) -> std::cmp::Ordering {
    a.at[0].total_cmp(&b.at[0]).then(a.at[1].total_cmp(&b.at[1]))
}
pub fn panes_of(clients: &[Win], view: i64) -> Vec<&Win> {
    let mut p: Vec<&Win> = clients.iter().filter(|c| c.view == view && !c.floating && c.mapped).collect();
    p.sort_by(reading);
    p
}
fn around(p: &[&Win]) -> ([f64; 2], [f64; 2]) {
    let least = |k: usize| p.iter().map(|c| c.at[k]).fold(f64::INFINITY, f64::min);
    let most = |k: usize| p.iter().map(|c| c.end(k)).fold(f64::NEG_INFINITY, f64::max);
    let at = [least(0), least(1)];
    (at, [most(0) - at[0], most(1) - at[1]])
}
/// Up to three pages together: the side of the one that has a side for itself. Two pages are told from the first one. None
/// for a page alone, and for two columns.
pub fn side_of(clients: &[Win], view: i64) -> Option<Side> {
    let p = panes_of(clients, view);
    if p.len() < 2 || p.iter().any(|c| c.full > 0) {
        return None;
    }
    let ([x, _], [w, h]) = around(&p);
    if p[0].size[0] >= w - 2.0 {
        return Some(Side::Up);
    }
    if p[p.len() - 1].size[0] >= w - 2.0 {
        return Some(Side::Down);
    }
    p.iter().find(|c| c.size[1] >= h - 2.0).map(|c| if c.at[0] <= x + 2.0 { Side::Left } else { Side::Right })
}
/// Whose side it is.
pub fn side_holder(clients: &[Win], view: i64) -> Option<&Win> {
    let p = panes_of(clients, view);
    match side_of(clients, view)? {
        Side::Down => p.last().copied(),
        Side::Right => p.iter().copied().reduce(|a, b| if b.at[0] > a.at[0] { b } else { a }),
        _ => p.first().copied(),
    }
}
/// Pages shown together, in two parts: left and right, or above and under (stacked). Up to three pages, one of them has a
/// part for itself (flip: the second part); from four on, two columns. change: how many must go to the left. turn: they are
/// too many for the side they have.
#[derive(Default)]
pub struct Columns<'a> {
    pub view: Option<i64>,
    pub left: Vec<&'a Win>,
    pub right: Vec<&'a Win>,
    pub change: i64,
    pub flip: bool,
    pub stacked: bool,
    pub turn: bool,
}
impl<'a> Columns<'a> {
    pub fn all(&self) -> Vec<&'a Win> {
        let (a, b) = if self.flip { (&self.right, &self.left) } else { (&self.left, &self.right) };
        a.iter().chain(b).copied().collect()
    }
}
pub fn columns<'a>(clients: &'a [Win], turned: &Turned) -> Columns<'a> {
    focused(clients).map_or_else(Columns::default, |now| columns_in(clients, now.view, turned))
}
/// turned: the views whose first page is on the right or under the others; the places alone do not tell them from two
/// columns that have just lost a page.
pub fn columns_in<'a>(clients: &'a [Win], view: i64, turned: &Turned) -> Columns<'a> {
    let mut panes = panes_of(clients, view);
    panes.sort_by(across);
    let (side, many) = (side_of(clients, view), panes.len() > 3);
    let flip = side.is_some_and(Side::far) && turned.get(&view) == Some(&true);
    if let Some(side) = side.filter(|s| s.upright()) {
        panes.sort_by(reading);
        let cut = if side == Side::Up { 1 } else { panes.len() - 1 };
        let right = panes.split_off(cut);
        return Columns { view: Some(view), change: if many { 1 } else if side == Side::Down && !flip { 1 - cut as i64 } else { 0 }, left: panes, right, flip, stacked: true, turn: many };
    }
    let left = panes.iter().filter(|c| c.at[0] <= panes[0].at[0] + 2.0).count();
    let right = panes.split_off(left);
    let all = left + right.len();
    let change = if flip { many as i64 } else if all < 2 { 0 } else { (all / 2).max(1) as i64 - left as i64 };
    Columns { view: Some(view), left: panes, right, change, flip, stacked: false, turn: flip && many }
}
/// What gives a side of the view to a page, there already or on its way. way: side the compositor gives to its first page;
/// swaps: exchanges that bring each page where it belongs; list: all of them in the order of the list, which is the one of
/// the screen. Four pages are two by two: masters says how many more, or fewer, the first column takes, all in one go.
#[derive(Debug, PartialEq)]
pub struct Give {
    pub way: Side,
    pub masters: i64,
    pub swaps: Vec<(String, String)>,
    pub list: Vec<String>,
}
fn exchange(have: &mut [String], want: &[String]) -> Vec<(String, String)> {
    let mut swaps = Vec::new();
    for (i, a) in want.iter().enumerate() {
        if have[i] != *a {
            let at = have.iter().position(|h| h == a).unwrap();
            swaps.push((have[i].clone(), a.clone()));
            have.swap(i, at)
        }
    }
    swaps
}
pub fn give_side(clients: &[Win], view: i64, address: &str, side: Side, turned: &Turned) -> Give {
    let c = columns_in(clients, view, turned);
    let mut have: Vec<String> = c.all().iter().map(|w| w.address.clone()).collect();
    let rest: Vec<String> = panes_of(clients, view).iter().map(|w| w.address.clone()).filter(|a| a != address).collect();
    let mut list = rest.clone();
    list.insert(if !side.far() { 0 } else if side == Side::Right { 1.min(rest.len()) } else { rest.len() }, address.into());
    if !have.iter().any(|a| a == address) {
        have.push(address.into())
    }
    // Two pages: always told from the first one, so that the share of the screen means the same thing.
    // Four: the compositor goes down the first column, then down the second one; the list goes from left to right, then down.
    let filled = if c.flip { 1 } else { c.left.len() };
    if list.len() > 3 {
        let masters = (list.len() / 2) as i64 - filled as i64;
        // A column that grows takes the page in focus, which is this one, or the next one when it was already there.
        if masters > 0 {
            let i = have.iter().position(|a| a == address).unwrap();
            let one = have.remove(if i < filled { filled } else { i });
            have.insert(filled.min(have.len()), one)
        }
        let want = if list.len() > 4 { have.clone() } else { [0, 2, 1, 3].map(|n: usize| list[n].clone()).to_vec() };
        return Give { way: Side::Left, masters, swaps: exchange(&mut have, &want), list };
    }
    let two = list.len() < 3;
    let want: Vec<String> = if two { list.clone() } else { [address.to_string()].into_iter().chain(rest).collect() };
    let way = if !two { side } else if side.upright() { Side::Up } else { Side::Left };
    Give { way, masters: 0, swaps: exchange(&mut have, &want), list }
}
/// The places on the screen, from left to right and from top to bottom, and the exchanges that put `wanted` (addresses, in
/// the order of the list) in these places.
pub fn exchanges(clients: &[Win], wanted: &[String], turned: &Turned) -> Vec<(String, String)> {
    let c = columns(clients, turned);
    let mut slots: Vec<&Win> = c.left.iter().chain(&c.right).copied().collect();
    slots.sort_by(reading);
    let mut slots: Vec<String> = slots.iter().map(|w| w.address.clone()).collect();
    if slots.len() < 2 || slots.len() != wanted.len() || c.change != 0 || wanted.iter().any(|a| !slots.contains(a)) {
        return Vec::new();
    }
    exchange(&mut slots, wanted)
}
/// The page on the left (by < 0) or on the right of this one; above or under it when nothing is on that side.
pub fn sideways<'a>(clients: &'a [Win], address: &str, by: i64) -> Option<&'a Win> {
    let now = clients.iter().find(|c| c.address == address)?;
    let next = |k: usize| {
        let o = 1 - k;
        let shared = |c: &Win| c.end(o).min(now.end(o)) - c.at[o].max(now.at[o]);
        let fits = |c: &&Win| c.address != address && c.view == now.view && !c.floating && c.mapped && shared(c) > 2.0 && if by < 0 { c.end(k) <= now.at[k] + 2.0 } else { c.at[k] >= now.end(k) - 2.0 };
        clients.iter().filter(fits).reduce(|a, b| if shared(b) > shared(a) { b } else { a })
    };
    next(0).or_else(|| side_of(clients, now.view).filter(|s| s.upright()).and_then(|_| next(1)))
}

/// Lines between pages: one between the two columns (or under the page above), one between the pages of a column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub key: String,
    pub vertical: bool,
    pub at: f64,
    /// What it shares: from where, and how much.
    pub from: f64,
    pub size: f64,
    pub start: f64,
    pub length: f64,
    pub address: String,
    pub flip: bool,
}
pub fn dividers(clients: &[Win], turned: &Turned) -> Vec<Line> {
    let Some(now) = focused(clients) else { return Vec::new() };
    if clients.iter().any(|c| c.view == now.view && c.full > 0) {
        return Vec::new();
    }
    let c = columns(clients, turned);
    let Some(last) = c.right.last() else { return Vec::new() };
    let main = c.left[0];
    if c.stacked {
        let (x, width) = (main.at[0], last.end(0) - main.at[0]);
        let mut out = vec![Line { key: "main".into(), at: main.end(1), from: main.at[1], size: last.end(1) - main.at[1], start: x, length: width, flip: c.flip, ..Line::default() }];
        for row in [&c.left, &c.right] {
            out.extend(row[..row.len() - 1].iter().map(|p| Line { key: p.address.clone(), vertical: true, at: p.end(0), from: x, size: width, start: p.at[1], length: p.size[1], address: p.address.clone(), flip: false }))
        }
        return out;
    }
    let edge = main.end(0);
    if c.right.iter().any(|p| p.at[0] < edge - 2.0) {
        return Vec::new();
    }
    let far = c.right.iter().map(|p| p.end(0)).fold(f64::NEG_INFINITY, f64::max);
    let mut out = vec![Line { key: "main".into(), vertical: true, at: edge, from: main.at[0], size: far - main.at[0], start: main.at[1], length: c.left[c.left.len() - 1].end(1) - main.at[1], flip: c.flip, ..Line::default() }];
    for list in [&c.left, &c.right] {
        let (top, end) = (list[0].at[1], list[list.len() - 1].end(1));
        out.extend(list[..list.len() - 1].iter().map(|p| Line { key: p.address.clone(), at: p.end(1), from: top, size: end - top, start: p.at[0], length: p.size[0], address: p.address.clone(), ..Line::default() }))
    }
    out
}
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub line: Line,
    pub ratio: f64,
    pub label: &'static str,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub vertical: bool,
    pub at: f64,
    pub start: f64,
    pub length: f64,
    pub label: &'static str,
}
/// The lines that are held, as they are drawn: where each one is now, and its ends on the lines it touched, which move too.
/// edge: the one of the bar when it is pulled with them, before and now; all the lines that stand then keep their share of
/// what is left.
pub fn guides(held: &[Held], edge: Option<(f64, f64)>, lines: &[Line]) -> Vec<Guide> {
    let at = |l: &Line, ratio: f64| {
        let from = edge.filter(|e| l.vertical && (l.from - e.0).abs() <= 10.0).map_or(l.from, |e| e.1);
        from + ratio * (l.from + l.size - from)
    };
    let mut moved: Vec<(bool, f64, f64)> = held.iter().map(|h| (h.line.vertical, h.line.at, at(&h.line, h.ratio))).collect();
    if let Some((was, now)) = edge {
        moved.push((true, was, now));
        moved.extend(lines.iter().filter(|l| l.vertical && !held.iter().any(|h| h.line.key == l.key)).map(|l| (true, l.at, at(l, (l.at - l.from) / l.size))))
    }
    held.iter().map(|h| {
        let l = &h.line;
        let end = |v: f64| moved.iter().find(|m| m.0 != l.vertical && (m.1 - v).abs() <= 10.0).map_or(v, |m| m.2);
        let start = end(l.start);
        Guide { vertical: l.vertical, at: at(l, h.ratio), start, length: (end(l.start + l.length) - start).max(0.0), label: h.label }
    }).collect()
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cross {
    pub x: f64,
    pub y: f64,
    pub keys: Vec<String>,
}
/// Where lines meet, three or four areas around. Lines that cross another one at nearly the same place are one crossing.
pub fn crossings(lines: &[Line], reach: f64) -> Vec<Cross> {
    let along = |l: &Line, v: f64| v >= l.start - reach && v <= l.start + l.length + reach;
    let mut out: Vec<Cross> = Vec::new();
    for v in lines.iter().filter(|l| l.vertical) {
        for h in lines.iter().filter(|l| !l.vertical) {
            if !along(v, h.at) || !along(h, v.at) {
                continue;
            }
            match out.iter_mut().find(|c| (c.x - v.at).abs() <= reach && (c.y - h.at).abs() <= reach) {
                Some(near) => [&v.key, &h.key].into_iter().for_each(|k| if !near.keys.contains(k) { near.keys.push(k.clone()) }),
                None => out.push(Cross { x: v.at, y: h.at, keys: vec![v.key.clone(), h.key.clone()] }),
            }
        }
    }
    out
}
const SHARES: [(f64, &str); 5] = [(1.0 / 4.0, "1/4"), (1.0 / 3.0, "1/3"), (1.0 / 2.0, "1/2"), (2.0 / 3.0, "2/3"), (3.0 / 4.0, "3/4")];
/// Pull a divider to the obvious fractions when it comes within 22 px of one.
pub fn snap(ratio: f64, size: f64) -> (f64, &'static str) {
    let value = ratio.clamp(0.1, 0.9);
    SHARES.into_iter().find(|f| (value - f.0).abs() * size <= 22.0).unwrap_or((value, ""))
}
/// Next usual size of the left pane.
pub fn next_ratio(ratio: f64, by: i64) -> f64 {
    if by > 0 { SHARES.iter().find(|r| r.0 > ratio + 0.01).unwrap_or(&SHARES[4]).0 } else { SHARES.iter().rev().find(|r| r.0 < ratio - 0.01).unwrap_or(&SHARES[0]).0 }
}

/// A video that plays out of sight, alone in its window: Chrome believes it is seen and goes on drawing it. Behind the page
/// of another window it only keeps its sound. Which one, and behind whom.
pub fn tuckable(items: &[Item], tabs: &[Tab]) -> Option<(i64, i64)> {
    let free = |i: &&Item| i.tab() && i.view.is_none() && i.free() && !i.locked;
    let page = items.iter().filter(free).find(|i| !i.shown && i.pane && i.sound.as_ref().is_some_and(|s| s.video && s.playing == Some(true)) && tabs.iter().filter(|t| t.window == i.window).count() == 1)?;
    Some((page.id, behind(items, page.window)?))
}
/// The window that can take the page of this one behind its own: the one on the screen first, so that hidden ones all end up
/// there instead of keeping each other awake.
pub fn behind(items: &[Item], window: i64) -> Option<i64> {
    let can = || items.iter().filter(|i| i.tab() && i.view.is_none() && i.free() && !i.locked && i.pane && i.window != window);
    can().find(|i| i.shown).or_else(|| can().next()).map(|i| i.window)
}
/// Pages out of sight, alone in their window. Chrome never puts the only page of a window to sleep: once they have been left
/// for a while, they go behind another one. Not those that are pinned, that play something, or that are part of a group.
pub fn lonely(items: &[Item], tabs: &[Tab]) -> Vec<i64> {
    let alone = |i: &Item| { let mut own = tabs.iter().filter(|t| t.window == i.window); own.next().is_some_and(|t| !t.popup && !t.loading) && own.next().is_none() };
    items.iter().filter(|i| i.tab() && i.pane && !i.shown && !i.address.is_empty() && i.view.is_none() && i.free() && !i.locked && !i.audible && i.sound.is_none()).filter(|i| alone(i) && behind(items, i.window).is_some()).map(|i| i.id).collect()
}

// ---- Floating pages --------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
/// Where a floating page goes: half of the room, in the middle or under the pointer, always reachable.
pub fn float_box(area: Area, at: Option<(f64, f64)>, own: Option<[f64; 4]>) -> Area {
    let w = (area.w - 24.0).min(own.map_or((area.w * 0.5).round().max(520.0), |b| b[2]));
    let h = (area.h - 36.0).min(own.map_or((area.h * 0.62).round(), |b| b[3]));
    let (x, y) = match (own, at) {
        (Some(b), _) => (b[0], b[1]),
        (_, Some((x, y))) => (x - w / 2.0, y + 6.0),
        _ => (area.x + (area.w - w) / 2.0, area.y + (area.h - h) / 2.0),
    };
    keep_inside(area, x.round(), y.round(), w, h)
}
/// All of it inside an area, made smaller when it is larger than that.
pub fn keep_inside(area: Area, x: f64, y: f64, w: f64, h: f64) -> Area {
    let (w, h) = (w.min(area.w), h.min(area.h));
    Area { x: x.min(area.x + area.w - w).max(area.x), y: y.min(area.y + area.h - h).max(area.y), w, h }
}
/// Where a floating window that is badly placed goes; nothing when it is well placed. It stays in `area`, the room beside the
/// bar; one that had put itself in the middle of the whole screen (`mid`) goes to the middle of that room.
/// screen: for one that was put over the bar by hand, the whole screen.
pub fn aside(area: Area, mid: f64, at: [f64; 2], size: [f64; 2], screen: Option<Area>) -> Option<Area> {
    let centred = (at[0] + size[0] / 2.0 - mid).abs() < 3.0;
    let x = if screen.is_none() && at[0] < area.x && centred { (area.x + (area.w - size[0].min(area.w)) / 2.0).round() } else { at[0] };
    let b = keep_inside(screen.unwrap_or(area), x, at[1], size[0], size[1]);
    ([b.x, b.y] != at || [b.w, b.h] != size).then_some(b)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    Move,
    LeftTop,
    RightTop,
    LeftBottom,
    RightBottom,
}
/// A floating page pulled by one of its corners: the opposite corner stays.
pub fn stretched(area: Area, g: Area, corner: Corner, dx: f64, dy: f64) -> Area {
    let (left, top) = (matches!(corner, Corner::LeftTop | Corner::LeftBottom), matches!(corner, Corner::LeftTop | Corner::RightTop));
    let (right, bottom) = (g.x + g.w, g.y + g.h);
    let w = (if left { (g.w - dx).min(right - area.x) } else { (g.w + dx).min(area.x + area.w - g.x) }).max(260.0);
    let h = (if top { (g.h - dy).min(bottom - area.y) } else { (g.h + dy).min(area.y + area.h - g.y) }).max(140.0);
    Area { x: if left { right - w } else { g.x }, y: if top { bottom - h } else { g.y }, w, h }
}

// ---- Memory of the rows: their space, order and views survive a restart of the bar, of Chrome or of the computer ----
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub key: String,
    pub window: bool,
    pub n: f64,
    pub home: String,
    pub url: String,
    pub app: String,
    pub title: String,
    pub pin: bool,
    pub low: f64,
    pub low_wide: f64,
    pub front: bool,
    pub deck: bool,
    pub hover: Option<[f64; 4]>,
    pub kept: bool,
    pub view: Option<i64>,
    pub side: Option<Side>,
    pub ratio: f64,
}
impl Saved {
    pub fn read(v: &Value) -> Saved {
        let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
        Saved {
            key: word(v, "key"), window: v["kind"] == "window", n: n("n"), home: word(v, "home"), url: word(v, "url"), app: word(v, "app"), title: String::new(),
            pin: yes(v, "pin"), low: n("low"), low_wide: n("lowWide"), front: yes(v, "front"), deck: yes(v, "deck"),
            hover: v["hover"].as_array().filter(|a| a.len() == 4).map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0))), kept: yes(v, "kept"),
            view: v["view"].as_i64(), side: Side::read(v["side"].as_str().unwrap_or("")), ratio: n("ratio"),
        }
    }
    pub fn write(&self) -> Value {
        let mut r = json!({"key": self.key, "kind": if self.window { "window" } else { "tab" }, "n": self.n, "home": self.home});
        r[if self.window { "app" } else { "url" }] = if self.window { &self.app } else { &self.url }.as_str().into();
        for (k, on) in [("pin", self.pin), ("front", self.front), ("deck", self.deck), ("kept", self.kept)] {
            if on {
                r[k] = true.into()
            }
        }
        for (k, n) in [("low", self.low), ("lowWide", self.low_wide), ("ratio", self.ratio)] {
            if n > 0.0 {
                r[k] = n.into()
            }
        }
        if let Some(b) = self.hover {
            r["hover"] = json!(b)
        }
        if let Some(view) = self.view {
            r["view"] = view.into()
        }
        if let Some(side) = self.side {
            r["side"] = side.name().into()
        }
        r
    }
}
/// Finds which open rows are the remembered ones; `known` rows are left alone. What is found leaves `rows`.
pub fn recall(rows: &mut Vec<Saved>, items: &[Item], known: &HashSet<String>) -> HashMap<String, Saved> {
    let mut found: HashMap<String, Saved> = HashMap::new();
    for by_key in [true, false] {
        for i in items.iter().filter(|i| !i.gap() && !known.contains(&i.key)) {
            if found.contains_key(&i.key) {
                continue;
            }
            let same = |r: &Saved| r.window != i.tab() && (if r.window { r.app == i.app } else { r.url == i.url }) && (!by_key || r.key == i.key);
            if let Some(at) = rows.iter().position(same) {
                found.insert(i.key.clone(), rows.remove(at));
            }
        }
    }
    found
}
/// What is kept of the open rows. Windows that float by themselves do not come back.
pub fn snapshot(items: &[Item], homes: &HashMap<String, String>, clients: &[Win]) -> Vec<Saved> {
    let by: HashMap<&str, &Win> = clients.iter().map(|c| (&*c.address, c)).collect();
    let lasts = |i: &&Item| if i.tab() { !i.url.is_empty() && i.url.len() < 4096 } else { by.get(&*i.address).is_some_and(|w| !i.born && (!i.free() || !w.floating)) };
    items.iter().filter(lasts).enumerate().map(|(n, i)| {
        let own = by.get(&*i.address);
        let mut r = Saved { key: i.key.clone(), window: !i.tab(), n: n as f64, home: homes.get(&i.key).cloned().unwrap_or_default(), pin: i.locked, low: i.low, low_wide: i.low_wide, front: i.low > 0.0 && i.front, deck: i.deck, ..Saved::default() };
        if i.tab() { r.url = i.url.clone() } else { r.app = i.app.clone() }
        if let Some(w) = own.filter(|_| i.hover) {
            r.hover = Some([w.at[0], w.at[1], w.size[0], w.size[1]]);
            r.kept = i.kept
        }
        let Some(view) = i.view else { return r };
        // Together with others: the first one also remembers how the screen is shared.
        r.view = Some(view);
        let (panes, side) = (panes_of(clients, view), side_of(clients, view));
        r.side = side.filter(|s| *s != Side::Left);
        if i.block == Block::First {
            let k = side.is_some_and(Side::upright) as usize;
            let (at, all) = around(&panes);
            let own: Vec<&Win> = if k == 1 { panes.clone() } else { clients.iter().filter(|c| c.view == view && !c.floating && c.mapped).collect() };
            let first = own.iter().copied().reduce(|a, b| if b.at[k] < a.at[k] { b } else { a });
            if let Some(first) = first.filter(|_| panes.len() > 1 && all[k] > 0.0) {
                r.ratio = ((first.end(k) - at[k]) / all[k] * 10000.0).round() / 10000.0
            }
        }
        r
    }).collect()
}
/// Views to build again: pages to put together one after the other, then which one has a side for itself, and how much.
#[derive(Clone, Debug, PartialEq)]
pub enum Join {
    Pair { left: String, right: String, up: bool },
    Hold { key: String, side: Side, ratio: f64, tries: u32 },
}
pub fn joins(placed: &HashMap<String, Saved>) -> Vec<Join> {
    let mut views: std::collections::BTreeMap<i64, Vec<(&String, &Saved)>> = Default::default();
    placed.iter().for_each(|p| if let Some(v) = p.1.view { views.entry(v).or_default().push(p) });
    let mut out = Vec::new();
    for mut list in views.into_values().filter(|l| l.len() > 1) {
        list.sort_by(|a, b| a.1.n.total_cmp(&b.1.n));
        let side = list[0].1.side.unwrap_or(Side::Left);
        out.extend(list.windows(2).map(|p| Join::Pair { left: p[0].0.clone(), right: p[1].0.clone(), up: side == Side::Up }));
        let holder = match side { Side::Right => 1, Side::Down => list.len() - 1, _ => 0 };
        out.push(Join::Hold { key: list[holder].0.clone(), side, ratio: list[0].1.ratio, tries: 0 })
    }
    out
}

// ---- Battery, levels, time ---------------------------------------------------------------------
/// One warning for each step down, forgotten once plugged in: the new memory, and the step that was just passed or 0.
pub fn battery_step(charge: i64, unplugged: bool, warned: i64) -> (i64, i64) {
    if !unplugged {
        return (100, 0);
    }
    match [3, 5, 15].into_iter().find(|s| charge <= *s) {
        Some(step) if step < warned => (step, step),
        _ => (warned, 0),
    }
}
pub fn duration(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as i64;
    match (m / 60, m % 60) {
        _ if m < 1 => String::new(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}
/// Next step up or down from any value: 7 goes to 10 or 5, and 5 goes down to the lowest value.
pub fn stepped(value: f64, up: bool, step: f64) -> f64 {
    if up { (value / step + 1e-6).floor() * step + step } else { (value / step - 1e-6).ceil() * step - step }
}
/// Minutes and seconds, hours when there are some.
pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as i64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
/// How long ago, in one short word.
pub fn ago(ms: f64) -> String {
    match (ms / 60000.0).floor() as i64 {
        m if m < 1 => "now".into(),
        m if m < 60 => format!("{m}m"),
        m if m < 1440 => format!("{}h", m / 60),
        m => format!("{}d", m / 1440),
    }
}
/// Pieces of a date, words and what separates them, told apart: is it the time?
fn pieces(text: &str) -> Vec<(String, bool, bool)> {
    let mut out: Vec<(String, bool, bool)> = Vec::new();
    for c in text.chars() {
        let space = c.is_whitespace();
        match out.last_mut() {
            Some(l) if l.1 == space => l.0.push(c),
            _ => out.push((c.to_string(), space, false)),
        }
    }
    for p in &mut out {
        let b = p.0.as_bytes();
        let half = ["am", "pm", "a.m.", "p.m."].contains(&&*p.0.to_lowercase());
        p.2 = half || b.windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b':' && w[2].is_ascii_digit())
    }
    out
}
/// A date that fits: its last words go first, the time always stays. In pieces, the time as it is and the rest quieter.
pub fn shorter(text: &str, room: f32, measure: &mut dyn FnMut(&str) -> f32) -> Vec<(String, bool)> {
    let mut words = pieces(text);
    let edge = |c: char| c.is_whitespace() || "·|,/–—-".contains(c);
    loop {
        let all: String = words.iter().map(|w| &*w.0).collect();
        let fits = measure(all.trim_matches(edge)) <= room;
        let last = words.iter().rposition(|w| !w.1 && !w.2);
        let Some(at) = last.filter(|_| !fits) else { break };
        words.drain(at.saturating_sub(1)..(at.saturating_sub(1) + 2).min(words.len()));
    }
    while words.first().is_some_and(|w| w.0.trim_matches(edge).is_empty()) {
        words.remove(0);
    }
    while words.last().is_some_and(|w| w.0.trim_matches(edge).is_empty()) {
        words.pop();
    }
    if let Some(w) = words.last_mut() {
        w.0.truncate(w.0.trim_end_matches(edge).len())
    }
    let mut out: Vec<(String, bool)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        // The space between the time and "am" is part of the time.
        let time = w.2 || w.1 && i > 0 && words[i - 1].2 && words.get(i + 1).is_some_and(|n| n.2);
        match out.last_mut() {
            Some(l) if l.1 == time => l.0.push_str(&w.0),
            _ => out.push((w.0.clone(), time)),
        }
    }
    out
}
/// A moment of the clock on the wall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    pub year: i64,
    pub month: usize,
    pub day: usize,
    pub weekday: usize,
    pub hour: usize,
    pub minute: usize,
    pub second: usize,
}
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// The date written with the codes of Qt: HH:mm, ddd d MMM… Words between quotes are kept as they are.
pub fn write_date(format: &str, t: &Moment) -> String {
    let c: Vec<char> = format.chars().collect();
    let (mut out, mut i, mut quoted) = (String::new(), 0, false);
    let noon = { let f = format.to_lowercase(); let bare: String = f.split('\'').step_by(2).collect(); bare.contains("ap") || bare.contains('a') };
    while i < c.len() {
        if c[i] == '\'' {
            if c.get(i + 1) == Some(&'\'') { out.push('\''); i += 1 } else { quoted = !quoted }
            i += 1;
            continue;
        }
        let run = c[i..].iter().take_while(|x| **x == c[i]).count();
        let two = |n: usize, v: usize| if n > 1 { format!("{v:02}") } else { v.to_string() };
        let half = (t.hour + 11) % 12 + 1;
        let (used, text) = match c[i] {
            _ if quoted => (1, c[i].to_string()),
            'H' => (run.min(2), two(run, t.hour)),
            'h' => (run.min(2), two(run, if noon { half } else { t.hour })),
            'm' => (run.min(2), two(run, t.minute)),
            's' => (run.min(2), two(run, t.second)),
            'd' => (run.min(4), match run { 1 | 2 => two(run, t.day), 3 => DAYS[t.weekday][..3].into(), _ => DAYS[t.weekday].into() }),
            'M' => (run.min(4), match run { 1 | 2 => two(run, t.month + 1), 3 => MONTHS[t.month][..3].into(), _ => MONTHS[t.month].into() }),
            'y' if run >= 4 => (4, t.year.to_string()),
            'y' if run >= 2 => (2, format!("{:02}", t.year % 100)),
            'A' | 'a' => {
                let word = if t.hour < 12 { "AM" } else { "PM" };
                (if matches!(c.get(i + 1), Some('P' | 'p')) { 2 } else { 1 }, if c[i] == 'a' { word.to_lowercase() } else { word.into() })
            }
            o => (1, o.to_string()),
        };
        out += &text;
        i += used
    }
    out
}
/// Two on each line, the long ones alone.
pub fn paired<T: Clone>(list: &[T], mut long: impl FnMut(&T) -> bool) -> Vec<Vec<T>> {
    let (mut out, mut free): (Vec<Vec<T>>, _) = (Vec::new(), false);
    for v in list {
        let alone = long(v);
        if !alone && free { out.last_mut().unwrap().push(v.clone()); free = false } else { out.push(vec![v.clone()]); free = !alone }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alt_tab_goes_from_the_last_page_seen_to_the_oldest() {
        let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        let rows = words("a b c d e");
        assert_eq!(last_seen("a", &words("a d gone b"), &rows), words("a d b c e"));
        // From an empty place, the first press is the last page seen.
        assert_eq!(last_seen("", &words("d b"), &rows)[1..], words("d b a c e"));
        assert_eq!(last_seen("a", &[], &words("a")), words("a"));
    }
    #[test]
    fn a_conversation_out_of_sight_is_never_given_the_keyboard() {
        for (url, title) in [("https://web.whatsapp.com/", "WhatsApp"), ("https://x.com/messages", "X"), ("https://app.slack.com/client/1", "Slack"), ("https://forum.fr/", "(3) Forum"), ("https://chat.exemple.fr/", "• Salon"), ("", "?")] {
            assert!(talks(url, title), "{url} {title}")
        }
        for (url, title) in [("https://www.youtube.com/watch?v=1", "Un film (2026)"), ("https://netflix.com/", "Netflix"), ("https://github.com/a?b=https://x.com/", "a"), ("http://localhost:8080/", "code")] {
            assert!(!talks(url, title), "{url} {title}")
        }
    }
}
