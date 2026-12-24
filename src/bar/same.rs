//! The rules of the bar (logic.rs, find.rs) on made-up screens: each line of rules.jsonl is a question and the answer that was
//! checked. When a rule changes on purpose, change its lines. VANTA_REF: another file of the same kind.
use super::{find, find::*, logic::*};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
fn n(v: &Value) -> f64 { v.as_f64().unwrap_or(0.0) }
fn s(v: &Value) -> String { v.as_str().unwrap_or("").into() }
fn strings(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().map(s).collect() }
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|b| same(v, b))),
        _ => a == b,
    }
}
fn area(b: Area) -> Value { json!({"x": b.x, "y": b.y, "w": b.w, "h": b.h}) }
#[test]
fn the_rules_hold() {
    let own = std::env::var("VANTA_REF").ok().map(|path| std::fs::read_to_string(path).unwrap());
    let text = own.as_deref().unwrap_or(include_str!("rules.jsonl"));
    let lines: Vec<&str> = text.lines().collect();
    let bad: HashMap<String, usize> = std::thread::scope(|t| {
        let parts: Vec<_> = lines.chunks(lines.len() / 4 + 1).map(|c| t.spawn(|| compare(c))).collect();
        let mut all = HashMap::new();
        parts.into_iter().for_each(|p| p.join().unwrap().into_iter().for_each(|(k, n)| *all.entry(k).or_default() += n));
        all
    });
    assert!(bad.is_empty(), "{bad:?}")
}
fn compare(cases: &[&str]) -> HashMap<String, usize> {
    let mut bad: HashMap<String, usize> = HashMap::new();
    for l in cases {
        let l: Value = serde_json::from_str(l).unwrap();
        let (f, a, want) = (s(&l["f"]), &l["a"], &l["r"]);
        let clients: Vec<Win> = a["clients"].as_array().into_iter().flatten().map(Win::read).collect();
        let tabs: Vec<Tab> = a["tabs"].as_array().into_iter().flatten().map(Tab::read).collect();
        let turned: Turned = a["turned"].as_object().into_iter().flatten().map(|(k, v)| (k.parse().unwrap(), v == true)).collect();
        let map: HashMap<i64, String> = a["map"].as_object().into_iter().flatten().map(|(k, v)| (k.parse().unwrap(), s(v))).collect();
        let keys = strings(&a["keys"]);
        let mut items = if a["map"].is_object() { build_items(&tabs, &clients, &map, &keys) } else { Vec::new() };
        for u in a["up"].as_array().into_iter().flatten() {
            let i = items.iter_mut().find(|i| i.key == s(&u["key"])).unwrap();
            (i.low, i.low_wide, i.locked, i.deck, i.front) = (n(&u["low"]), n(&u["lowWide"]), u["locked"] == true, u["deck"] == true, u["front"] == true)
        }
        let refs: Vec<&Item> = items.iter().collect();
        let extra = |i: &Item| n(&a["extra"][&i.key]);
        let (two, width, x, y, key, v) = (a["two"] == true, n(&a["width"]), n(&a["x"]), n(&a["y"]), s(&a["key"]), a["v"].as_i64().unwrap_or(0));
        let lay = |l: Lay| json!({"rows": l.rows.iter().map(|(k, r)| (k.clone(), json!([r.x, r.y, r.w, r.cut, r.down, r.extra]))).collect::<serde_json::Map<_, _>>(), "height": l.height, "count": l.count, "page": l.page, "tall": l.tall});
        let block = |b: Block| match b { Block::Alone => "", Block::First => "first", Block::Middle => "middle", Block::Last => "last" };
        let names = |l: &[&Win]| l.iter().map(|w| w.address.clone()).collect::<Vec<_>>();
        let at = |w: &Value| [n(&w[0]), n(&w[1])];
        let got = match &*f {
            "map" => { let prev = a["prev"].as_object().unwrap().iter().map(|(k, v)| (k.parse().unwrap(), s(v))).collect(); json!(map_windows(&tabs, &clients, &prev).into_iter().map(|(k, v)| (k.to_string(), v)).collect::<HashMap<_, _>>()) }
            "items" => {
                let short = |i: &Item| json!([i.key, i.address, i.title, i.url, i.app, i.audible, i.muted, i.pane, i.hover, i.kept, i.born, i.shown, i.active, i.view, block(i.block), i.sound.is_some()]);
                let b = |i: &Value, k: &str| i[k] == true;
                let old: Vec<Value> = want.as_array().unwrap().iter().map(|i| json!([i["key"], i["address"], i["title"], s(&i["url"]), s(&i["app"]), b(i, "audible"), b(i, "muted"), b(i, "paneActive"), b(i, "hover"), b(i, "kept"), b(i, "born"), b(i, "shown"), b(i, "active"), i["view"], i["block"], i["sound"].is_object()])).collect();
                let new: Vec<Value> = items.iter().map(short).collect();
                if old != new { println!("items {old:?}\n      {new:?}"); *bad.entry(f.clone()).or_default() += 1 }
                want.clone()
            }
            "lines" => lay(lines(&refs, two, width, 40.0, &extra)),
            "stack" => lay(stack(&refs, two, width, 40.0, &extra, 200.0, 6.0)),
            "under" => under(&lines(&refs, two, width, 40.0, &extra), &refs, width, 40.0, x, y).map_or(Value::Null, |u| json!({"index": u.0, "part": u.1})),
            "landing" => { let l = landing(&refs, &key, width, 40.0, &extra, x, y); json!([l.index, l.x, l.y, l.w]) }
            "shifted" => json!(shifted(&items, &key, a["by"].as_i64().unwrap())),
            "moved" => json!(moved(&keys, &key, a["to"].as_u64().unwrap() as usize)),
            "gathered" => json!(gathered(&keys, &strings(&a["group"]), &key)),
            "sketch" => json!(sketch(items.iter().find(|i| i.key == key).unwrap(), &clients).iter().map(|p| json!([[p.x, p.y, p.w, p.h], p.mine, p.bar])).collect::<Vec<_>>()),
            "side" => json!([side_of(&clients, v).map_or("", Side::name), side_holder(&clients, v).map_or("", |w| &w.address)]),
            "columns" => { let c = columns_in(&clients, v, &turned); json!([names(&c.left), names(&c.right), c.change, c.flip, c.stacked, c.turn]) }
            "give" => { let g = give_side(&clients, v, &s(&a["address"]), Side::read(&s(&a["side"])).unwrap(), &turned); json!([g.way.name(), g.masters, g.swaps, g.list]) }
            "exchanges" => json!(exchanges(&clients, &strings(&a["want"]), &turned)),
            "sideways" => json!(sideways(&clients, &s(&a["address"]), a["by"].as_i64().unwrap()).map_or("", |w| &w.address)),
            "dividers" => json!(dividers(&clients, &turned).iter().map(|l| json!([l.key, l.vertical, l.at, l.from, l.size, l.start, l.length, l.flip])).collect::<Vec<_>>()),
            "crossings" => { let mut d = dividers(&clients, &turned); d.push(Line { key: "bar".into(), vertical: true, at: 240.0, length: 864.0, ..Line::default() }); json!(crossings(&d, 10.0).iter().map(|c| json!([c.x, c.y, c.keys])).collect::<Vec<_>>()) }
            "guides" => {
                let d = dividers(&clients, &turned);
                let held: Vec<Held> = a["held"].as_array().unwrap().iter().map(|h| Held { line: d.iter().find(|l| l.key == s(&h[0])).unwrap().clone(), ratio: n(&h[1]), label: ["", "1/4", "1/3", "1/2", "2/3", "3/4"].into_iter().find(|l| *l == s(&h[2])).unwrap() }).collect();
                json!(guides(&held, a["edge"].as_array().map(|e| (n(&e[0]), n(&e[1]))), &d).iter().map(|g| json!([g.vertical, g.at, g.start, g.length, g.label])).collect::<Vec<_>>())
            }
            "snapshot" => { let homes = a["homes"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), s(v))).collect(); Value::Array(snapshot(&items, &homes, &clients).iter().map(Saved::write).collect()) }
            "recall" => {
                let mut left: Vec<Saved> = a["snap"].as_array().unwrap().iter().map(Saved::read).collect();
                let known: HashSet<String> = strings(&a["known"]).into_iter().collect();
                let found = recall(&mut left, &items, &known);
                json!({"left": left.iter().map(Saved::write).collect::<Vec<_>>(), "found": found.iter().map(|(k, v)| (k.clone(), v.write())).collect::<serde_json::Map<_, _>>()})
            }
            "joins" => json!(joins(&a["found"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), Saved::read(v))).collect()).iter().map(|j| match j { Join::Pair { left, right, up } => json!([left, right, up]), Join::Hold { key, side, ratio, .. } => json!([key, side.name(), ratio]) }).collect::<Vec<_>>()),
            "tuck" => tuckable(&items, &tabs).map_or(Value::Null, |t| json!({"id": t.0, "windowId": t.1})),
            "lonely" => json!(lonely(&items, &tabs)),
            "popups" => json!(names(&popups(&tabs[..tabs.len().min(2)], &clients, &map))),
            "arrivals" => json!(clients.iter().filter(|c| arrival(c)).map(|c| c.address.clone()).collect::<Vec<_>>()),
            "box" => area(float_box(Area { x: 248.0, y: 28.0, w: 1280.0, h: 828.0 }, a["at"].as_object().map(|p| (n(&p["x"]), n(&p["y"]))), a["box"].as_array().map(|b| std::array::from_fn(|i| n(&b[i]))))),
            "aside" => aside(Area { x: 248.0, y: 28.0, w: 1280.0, h: 828.0 }, 768.0, at(&a["w"][0]), at(&a["w"][1]), (a["whole"] == true).then_some(Area { x: 8.0, y: 28.0, w: 1520.0, h: 828.0 })).map_or(Value::Null, area),
            "height" => json!(height(n(&a["want"]), n(&a["least"]), match &*s(&a["kind"]) { "loose" => Firm::Loose, "firm" => Firm::Shape, _ => Firm::Hand }, n(&a["room"]), a["rows"].as_u64().unwrap() as usize, 40.0, two)),
            "choices" => {
                let o = |s: &str| s.to_string();
                let past = Past { sites: vec![(o("web.whatsapp.com"), o("https://web.whatsapp.com/"), o("WhatsApp"), 9.0), (o("youtube.com"), o("https://www.youtube.com/"), o("YouTube"), 50.0), (o("github.com"), o("https://github.com/"), o("GitHub"), 1.0), (o("news.ycombinator.com"), o("https://news.ycombinator.com/"), o(""), 5.0)], pages: vec![(o("https://github.com/a/b"), o("Été à la mer"), 3.0, o("ete a la mer https://github.com/a/b")), (o("https://www.youtube.com/watch?v=1"), o("Vidéo"), 1.0, o("video https://www.youtube.com/watch?v=1")), (o("https://x.y/"), o(""), 9.0, o("https://x.y/"))] };
                let apps: Vec<App> = [("foot", "Terminal", "Terminal"), ("org.gimp.GIMP", "GNU Image Manipulation Program", "Image Editor"), ("steam", "Steam", ""), ("org.kde.kdenlive", "Kdenlive", "Video Editor"), ("tele", "Télé-objectif", "")].map(|a| App { id: o(a.0), name: o(a.1), generic: o(a.2), ..App::default() }).into();
                let actions: Vec<Action> = [("wifi", "Wi-Fi", "network internet"), ("lock", "Lock the screen", "verrouiller session"), ("chrome-settings", "Chrome settings", "options"), ("poweroff", "Shut down the computer", "eteindre")].map(|a| Action { id: o(a.0), text: o(a.1), words: a.2, ..Action::default() }).into();
                let files = [File { name: o("vanta"), path: o("/p/vanta"), place: o("/p"), project: true }, File { name: o("vidéo de vacances.mp4"), path: o("/v.mp4"), place: o("/"), project: false }];
                let items = [Item { key: o("t1"), title: o("YouTube – Accueil"), url: o("https://www.youtube.com/"), ..Item::default() }, Item { key: o("w1"), kind: Kind::Window, title: o("Terminal"), ..Item::default() }];
                let hints = [Hint { text: o("youtube music"), url: o("") }, Hint { text: o("x.y"), url: o("https://x.y/") }];
                json!(choices(&s(&a["q"]), &Around { items: &items, apps: &apps, actions: &actions, files: &files, past: &past, hints: &hints, ask: true, talk: "hier" }).iter().map(|c| {
                    let (kind, url, search) = match &c.pick { Pick::New => ("new", "", false), Pick::Talk => ("talk", "", false), Pick::App(_) => ("app", "", false), Pick::File(_) => ("file", "", false), Pick::Sum => ("sum", "", false), Pick::Web { url, search, .. } => ("web", &**url, *search), Pick::Open(_) => ("open", "", false), Pick::Do(_) => ("action", "", false), Pick::Ask(_) => ("ask", "", false) };
                    json!([c.key, kind, c.text, if kind == "talk" { "Claude" } else { &c.value }, c.rest, url, search])
                }).collect::<Vec<_>>())
            }
            "sum" => json!(sum(&s(&a["q"]))),
            "url" => json!([to_url(&s(&a["q"])), short_url(&s(&a["q"]))]),
            "shorter" => json!(shorter(&s(&a["text"]), n(&a["room"]) as f32, &mut |t| t.chars().count() as f32).iter().map(|p| &*p.0).collect::<String>()),
            "time" => { let v = n(&a["s"]); json!([duration(v), clock(v), ago(v * 9e4)]) }
            "step" => { let v = n(&a["v"]); let b = battery_step(v as i64, true, 15); json!([stepped(v, true, 5.0), stepped(v, false, 5.0), next_ratio(v / 100.0, 1), next_ratio(v / 100.0, -1), b.1, b.0]) }
            "same" => json!(find::same_page(&s(&a["a"]), &s(&a["b"]))),
            o => panic!("{o}"),
        };
        if !same(&got, want) {
            let c = bad.entry(f.clone()).or_default();
            *c += 1;
            if *c <= 2 { println!("{f}: {}\n  before {}\n  now    {}", a.to_string().chars().take(if a["clients"].is_null() { 400 } else { 0 }).collect::<String>(), want.to_string().chars().take(700).collect::<String>(), got.to_string().chars().take(700).collect::<String>()) }
        }
    }
    bad
}
