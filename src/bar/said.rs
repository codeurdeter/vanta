//! The words of Claude: paragraphs, titles, lists and code, without pictures (nothing is ever fetched). Links are only text.
use crate::screen::draw::*;
use crate::screen::text::Kind;
use super::ui::{Ui, IDLE, WHITE};

#[derive(Debug, PartialEq)]
enum Part {
    Words(String),
    Title(String),
    /// Its sign, how far it is.
    Item(String, usize, String),
    Code(String),
    Line,
}
/// Without the marks: stars, back quotes, and links as their words.
fn bare(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let (mut out, mut i, mut code) = (String::new(), 0, false);
    while i < c.len() {
        match c[i] {
            '`' => code = !code,
            '\\' if !code && c.get(i + 1).is_some_and(char::is_ascii_punctuation) => {
                i += 1;
                out.push(c[i])
            }
            '*' | '_' if !code => {
                let run = c[i..].iter().take_while(|x| **x == c[i]).count();
                let (before, after) = (i.checked_sub(1).map(|n| c[n]), c.get(i + run).copied());
                let word = |x: Option<char>| x.is_some_and(char::is_alphanumeric);
                // One that stands alone, or inside a word, is a real one.
                if before.is_none_or(char::is_whitespace) && after.is_none_or(char::is_whitespace) || c[i] == '_' && word(before) && word(after) {
                    out.extend(&c[i..i + run])
                }
                i += run - 1
            }
            '!' if !code && c.get(i + 1) == Some(&'[') => {}
            '[' if !code => {
                let end = c[i..].iter().position(|x| *x == ']').map(|n| i + n);
                match end.filter(|e| c.get(e + 1) == Some(&'(')).and_then(|e| Some((e, c[e..].iter().position(|x| *x == ')').map(|n| e + n)?))) {
                    Some((e, last)) => {
                        out.push_str(&bare(&c[i + 1..e].iter().collect::<String>()));
                        i = last
                    }
                    None => out.push('['),
                }
            }
            x => out.push(x),
        }
        i += 1
    }
    out
}
fn parts(text: &str) -> Vec<Part> {
    let (mut out, mut code, mut open): (Vec<Part>, Option<Vec<&str>>, bool) = (Vec::new(), None, false);
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with("```") {
            match code.take() {
                Some(c) => out.push(Part::Code(c.join("\n"))),
                None => code = Some(Vec::new()),
            }
            open = false;
            continue;
        }
        if let Some(c) = &mut code {
            c.push(l);
            continue;
        }
        let number = t.find(". ").filter(|n| (1..4).contains(n) && t[..*n].bytes().all(|b| b.is_ascii_digit()));
        let hashes = t.bytes().take_while(|b| *b == b'#').count();
        if t.is_empty() {
            open = false
        } else if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            out.push(Part::Title(bare(t[hashes..].trim())));
            open = false
        } else if t.len() > 2 && t.bytes().all(|b| b == b'-' || b == b'*' || b == b'_') {
            out.push(Part::Line);
            open = false
        } else if ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m)) || number.is_some() {
            let cut = number.map_or(2, |n| n + 2);
            let deep = (l.len() - l.trim_start().len()) / 2;
            out.push(Part::Item(number.map_or("•".into(), |n| t[..n + 1].into()), deep.min(4), bare(&t[cut..])));
            open = true
        } else if t.starts_with('|') && t.ends_with('|') {
            // A table: its cells on one line.
            if !t.bytes().all(|b| b"|-: ".contains(&b)) {
                out.push(Part::Words(t.trim_matches('|').split('|').map(|c| bare(c.trim())).collect::<Vec<_>>().join("  ·  ")))
            }
            open = false
        } else {
            let own = bare(t.trim_start_matches("> "));
            match out.last_mut().filter(|_| open) {
                Some(Part::Words(w) | Part::Item(_, _, w)) => {
                    w.push(' ');
                    w.push_str(&own)
                }
                _ => out.push(Part::Words(own)),
            }
            open = true
        }
    }
    // (still being written)
    if let Some(c) = code {
        out.push(Part::Code(c.join("\n")))
    }
    out
}
/// Says how high it is.
pub fn draw(u: &mut Ui, r: Rect, text: &str) -> i32 {
    let mut y = r.y;
    let space = u.px(6.0);
    for p in parts(text) {
        let at = |x: i32| rect(r.x + x, y, r.w - x, 1);
        y += match &p {
            Part::Words(t) => u.c.paragraph(at(0), t, 14.0, Kind::Plain, grey(WHITE), 500),
            Part::Title(t) => u.c.paragraph(at(0), t, 14.0, Kind::Bold, grey(WHITE), 20),
            Part::Item(sign, deep, t) => {
                let x = u.px(14.0) * *deep as i32;
                let w = u.c.width(sign, 14.0, Kind::Plain) + u.px(8.0);
                u.c.paragraph(rect(r.x + x, y, w, 1), sign, 14.0, Kind::Plain, grey(IDLE), 1);
                u.c.paragraph(rect(r.x + x + w, y, r.w - x - w, 1), t, 14.0, Kind::Plain, grey(WHITE), 200)
            }
            Part::Code(t) => {
                let m = u.px(6.0);
                let lines = |u: &mut Ui, tall: i32| t.lines().fold(y + m, |y, l| y + u.c.paragraph(rect(r.x + m, y, r.w - 2 * m, tall), if l.is_empty() { " " } else { l }, 12.0, Kind::Mono, grey(0xd4d4da), 20));
                let end = lines(u, 0);
                u.c.fill(rect(r.x, y, r.w, end + m - y), grey(0x151519));
                lines(u, 1);
                end + m - y
            }
            Part::Line => {
                u.c.fill(at(0), grey(0x3a3a42));
                1
            }
        } + space
    }
    (y - r.y - space).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_go_and_words_stay() {
        assert_eq!(bare("**Oui**, voir [la _page_](https://a.fr/x_y) et `a_b*c`, 2 * 3 = 6, snake_case"), "Oui, voir la page et a_b*c, 2 * 3 = 6, snake_case");
        assert_eq!(bare("![photo](x.png) \\*fin\\*"), "photo *fin*");
        let p = parts("# Titre\nun\ndeux\n\n- a\n  suite\n  - b\n1. c\n```sh\nls -l\n```\n---\n| x | y |\n|---|---|");
        assert_eq!(p, [Part::Title("Titre".into()), Part::Words("un deux".into()), Part::Item("•".into(), 0, "a suite".into()), Part::Item("•".into(), 1, "b".into()), Part::Item("1.".into(), 0, "c".into()), Part::Code("ls -l".into()), Part::Line, Part::Words("x  ·  y".into())]);
    }
}
