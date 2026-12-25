//! What the typed letters mean: how well they name something, with or without a slip of the fingers, and what was chosen for the
//! same letters before.
use super::find::plain;
use serde_json::{json, Value};
use unicode_normalization::char::is_combining_mark;

/// A name cut into words. `bits` are also cut inside them, as in LibreOffice: only first letters look there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Name {
    pub words: Vec<String>,
    pub bits: Vec<String>,
    pub whole: String,
}
impl Name {
    pub fn new(t: &str) -> Name {
        let cut = |inside: bool| {
            let (mut out, mut small) = (vec![String::new()], false);
            for c in t.chars() {
                let part = c.is_alphanumeric() || is_combining_mark(c);
                if !part || inside && small && c.is_uppercase() { out.push(String::new()) }
                if part { out.last_mut().unwrap().push(c) }
                small = c.is_lowercase()
            }
            out.into_iter().filter(|w| !w.is_empty()).map(|w| plain(&w)).collect::<Vec<_>>()
        };
        let words = cut(false);
        Name { bits: cut(true), whole: words.concat(), words }
    }
}
/// What is typed. `odd`: with signs that are no part of a name ("c++", "3-"): only the very same letters count.
pub struct Typed {
    pub text: String,
    pub name: Name,
    pub long: usize,
    pub odd: bool,
}
impl Typed {
    pub fn new(t: &str) -> Typed {
        let (text, name) = (plain(t.trim()), Name::new(t));
        Typed { long: name.whole.chars().count(), odd: name.whole.is_empty() || text.chars().any(|c| !c.is_alphanumeric() && !" -_'’".contains(c)), text, name }
    }
}

/// What a slip of the fingers is worth, whole or not finished yet; any other wrong letter.
pub const SLIP: f64 = 0.72;
const HALF: f64 = 0.68;
pub const OTHER: f64 = 0.5;
/// How well these letters name this, from 0 (not at all) to 1 (its whole name). From 0.6 on it is what most people would mean.
pub fn fit(q: &Typed, n: &Name) -> f64 {
    let t = &*q.name.whole;
    if q.odd || t.is_empty() || n.whole.is_empty() {
        return 0.0;
    }
    if n.whole == t {
        return 1.0;
    }
    if n.whole.starts_with(t) {
        return 0.95;
    }
    if q.long < 2 {
        return 0.0;
    }
    let tails: Vec<String> = (1..n.words.len()).map(|i| n.words[i..].concat()).collect();
    if let Some(i) = tails.iter().position(|w| w.starts_with(t)) {
        return if n.words[i + 1] == t || tails[i] == t { 0.88 } else { 0.84 };
    }
    let typed = &q.name.words;
    if typed.len() > 1 {
        let mut left = n.words.iter();
        if typed.iter().all(|w| left.any(|n| n.starts_with(&**w))) {
            return 0.8;
        }
        if typed.iter().all(|w| n.words.iter().any(|n| n.starts_with(&**w))) {
            return 0.74;
        }
    }
    // First letters: "vsc", "vscode", "gimp".
    match first_letters(t, &n.bits) {
        Some(used) if used == n.bits.len() && q.long > 2 => return 0.86,
        Some(_) => return if q.long > 2 { 0.7 } else { 0.6 },
        None => {}
    }
    let letters: Vec<char> = t.chars().collect();
    [&n.whole].into_iter().chain(&tails).enumerate().map(|(i, w)| slipped(&letters, w, n.words[i].chars().count())).fold(0.0, f64::max)
}
/// Each typed part starts one of the words, from the first one on and without a hole: how many words that takes.
fn first_letters(t: &str, bits: &[String]) -> Option<usize> {
    let (first, rest) = bits.split_first()?;
    let same = t.chars().zip(first.chars()).take_while(|(a, b)| a == b).count();
    (1..=same).rev().find_map(|n| {
        let left = &t[t.char_indices().nth(n).map_or(t.len(), |c| c.0)..];
        if left.is_empty() { Some(1) } else { first_letters(left, rest).map(|n| n + 1) }
    })
}
/// Two keys that touch each other, on a French or an English keyboard.
fn beside(a: char, b: char) -> bool {
    [["azertyuiop", "qsdfghjklm", "wxcvbn"], ["qwertyuiop", "asdfghjkl", "zxcvbnm"]].iter().any(|rows| {
        let at = |c: char| rows.iter().enumerate().find_map(|(y, r)| r.find(c).map(|x| (x as i32, y as i32)));
        matches!((at(a), at(b)), (Some(a), Some(b)) if (a.0 - b.0).abs() < 2 && (a.1 - b.1).abs() < 2)
    })
}
/// One wrong letter from four letters on, two from eight on. `word`: where the first word of this name ends.
fn slipped(t: &[char], name: &str, word: usize) -> f64 {
    let n: Vec<char> = name.chars().collect();
    if t.len() < 4 {
        return 0.0;
    }
    /// (usual, how far in the name, letters that are right again after the last slip, two letters exchanged)
    fn walk(t: &[char], n: &[char], at: usize, left: u8) -> Option<(bool, usize, usize, bool)> {
        let i = t.iter().zip(n).take_while(|(a, b)| a == b).count();
        if i == t.len() {
            return Some((true, at + i, i, false));
        }
        if left == 0 {
            return None;
        }
        let (rest, more, inside) = (&t[i..], &n[i..], at + i > 0);
        let then = |t: &[char], n: &[char], skip: usize, usual: bool, turned: bool| walk(t, n, at + i + skip, left - 1).map(|w| (w.0 && usual, w.1, w.2, w.3 || turned));
        let mut all = Vec::new();
        if rest.len() > 1 && more.len() > 1 && rest[0] == more[1] && rest[1] == more[0] { all.push(then(&rest[2..], &more[2..], 2, true, true)) }
        if inside && !more.is_empty() { all.push(then(rest, &more[1..], 1, true, false)) }
        if inside { all.push(then(&rest[1..], more, 0, i > 0 && rest[0] == t[i - 1], false)) }
        if !more.is_empty() { all.push(then(&rest[1..], &more[1..], 1, inside && beside(rest[0], more[0]), false)) }
        all.into_iter().flatten().max_by_key(|w| (w.0, w.2))
    }
    let Some((usual, end, right, turned)) = walk(t, &n, 0, if t.len() < 8 { 1 } else { 2 }) else { return 0.0 };
    let whole = end == word || end == n.len();
    match (usual && (t.len() > 4 || turned), whole) {
        (true, true) => SLIP,
        (true, false) if right > 1 && t.len() > 4 => HALF,
        (false, true) => OTHER,
        _ => 0.0,
    }
}

// ---- What was chosen before -------------------------------------------------------------------
/// Letters, what was chosen for them, how much that still counts, when it was last. Halved every three weeks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habits(pub Vec<(String, String, f64, f64)>);
const HALVED: f64 = 21.0 * 86_400_000.0;
/// The search itself, among the things that can be chosen.
pub const SEARCHED: &str = "web";
impl Habits {
    pub fn read(text: &str) -> Habits {
        let all: Vec<Value> = serde_json::from_str(text).unwrap_or_default();
        Habits(all.iter().filter_map(|e| Some((e[0].as_str()?.to_string(), e[1].as_str()?.to_string(), e[2].as_f64()?, e[3].as_f64()?))).take(600).collect())
    }
    pub fn write(&self) -> String {
        let all: Vec<Value> = self.0.iter().map(|e| json!([e.0, e.1, (e.2 * 1000.0).round() / 1000.0, e.3.round()])).collect();
        Value::Array(all).to_string()
    }
    fn weight(e: &(String, String, f64, f64), now: f64) -> f64 {
        e.2 * 0.5f64.powf((now - e.3).max(0.0) / HALVED)
    }
    pub fn learn(&mut self, letters: &str, what: &str, now: f64) {
        let letters = Name::new(letters).words.join(" ");
        if letters.is_empty() || letters.chars().count() > 40 {
            return;
        }
        match self.0.iter_mut().find(|e| e.0 == letters && e.1 == what) {
            Some(e) => (e.2, e.3) = (Self::weight(e, now) + 1.0, now),
            None => self.0.push((letters, what.into(), 1.0, now)),
        }
        if self.0.len() > 500 {
            self.0.sort_by(|a, b| Self::weight(b, now).total_cmp(&Self::weight(a, now)));
            self.0.truncate(400)
        }
    }
    pub fn knows(&self, letters: &str) -> bool {
        let letters = Name::new(letters).words.join(" ");
        self.0.iter().any(|e| e.0 == letters)
    }
    /// The part of each thing among what was chosen for these letters, from 0 to 1. The same word with more or fewer letters counts
    /// for half; a search counts for its own letters only.
    pub fn parts(&self, q: &Typed, now: f64) -> Vec<(&str, f64)> {
        let typed = q.name.words.join(" ");
        if typed.is_empty() {
            return Vec::new();
        }
        let near = |e: &str| if e == typed { 1.0 } else if e.starts_with(&*typed) || e.chars().count() > 2 && typed.starts_with(e) { 0.5 } else { 0.0 };
        let mut out: Vec<(&str, f64)> = Vec::new();
        for e in &self.0 {
            let w = near(&e.0) * Self::weight(e, now);
            if w == 0.0 || e.1 == SEARCHED && e.0 != typed {
                continue;
            }
            match out.iter_mut().find(|o| o.0 == e.1) { Some(o) => o.1 += w, None => out.push((&e.1, w)) }
        }
        let all: f64 = out.iter().map(|o| o.1).sum::<f64>() + 0.5;
        out.iter_mut().for_each(|o| o.1 /= all);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(q: &str, n: &str) -> f64 { fit(&Typed::new(q), &Name::new(n)) }
    #[test]
    fn letters_name_what_most_people_would_mean() {
        let code = "Visual Studio Code";
        assert!(of("vis", code) > of("code", code) && of("code", code) > of("cod", code) && of("cod", code) > of("vis cod", code));
        for (q, n) in [("vscode", code), ("vsc", code), ("wifi", "Wi-Fi"), ("wi-fi", "Wi-Fi"), ("gimp", "GNU Image Manipulation Program"), ("lo", "LibreOffice"), ("tele", "Télé-objectif"), ("TÉLÉ", "Télé-objectif"), ("obs stu", "OBS Studio"), ("studio obs", "OBS Studio")] {
            assert!(of(q, n) >= 0.6, "{q} {n}")
        }
        for (q, n) in [("", "Steam"), ("e", "Steam"), ("team", "Steam"), ("steam deck", "Steam"), ("c++", "Cheese"), ("live", "Kdenlive")] {
            assert_eq!(of(q, n), 0.0, "{q} {n}")
        }
    }
    #[test]
    fn a_slip_is_forgiven_and_another_word_is_not() {
        for (q, n) in [("steqm", "Steam"), ("setam", "Steam"), ("blendre", "Blender"), ("firfox", "Firefox"), ("chorme", "Google Chrome"), ("discrod", "Discord"), ("spotfy", "Spotify"), ("inkscpae", "Inkscape"), ("gooogle", "Google"), ("cdoe", "Visual Studio Code")] {
            assert!(of(q, n) >= HALF, "{q} {n} {}", of(q, n))
        }
        for (q, n) in [("stream", "Steam"), ("point", "Paint"), ("core", "Code"), ("stem", "Steam"), ("disco", "Disks"), ("music", "MuseScore"), ("blanc", "Blender"), ("trame", "Frame"), ("firewall", "Firefox")] {
            assert!(of(q, n) <= OTHER, "{q} {n} {}", of(q, n))
        }
    }
    #[test]
    fn habits_fade_and_follow_the_last_choices() {
        let (mut h, day) = (Habits::default(), 86_400_000.0);
        h.learn("St", "asteam", 0.0);
        let part = |h: &Habits, q: &str, k: &str, now: f64| h.parts(&Typed::new(q), now).into_iter().find(|p| p.0 == k).map_or(0.0, |p| p.1);
        assert!(part(&h, "st", "asteam", 0.0) > 0.6 && part(&h, "s", "asteam", 0.0) > 0.4 && part(&h, "x", "asteam", 0.0) == 0.0);
        h.learn("st", "alutris", 60.0 * day);
        assert!(part(&h, "st", "alutris", 60.0 * day) > 3.0 * part(&h, "st", "asteam", 60.0 * day));
        assert_eq!(Habits::read(&h.write()), h);
        (0..700).for_each(|n| h.learn(&format!("w{n}"), "x", 61.0 * day));
        assert!(h.0.len() <= 500 && Habits::read("no").0.is_empty())
    }
}
