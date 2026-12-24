//! What the bar is made of: flat blocks that answer over their whole surface, lines to pull along, fields. Everything is drawn again
//! from what the bar knows each time it changes; only what differs reaches the screen (draw.rs).
use super::bar::Bar;
use crate::screen::draw::*;
use super::logic;
use crate::screen::text::{Kind, Style, Text};
use crate::screen::wl::Cursor;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Which block: its kind, and what it is about.
pub type Name = (&'static str, u64);
pub type Do = Rc<dyn Fn(&mut Bar)>;
pub type Click = Rc<dyn Fn(&mut Bar, u8)>;
pub type Set = Rc<dyn Fn(&mut Bar, f64, bool)>;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    /// Where, from the corner of the surface, in whole pixels.
    Down(f64, f64),
    Move(f64, f64),
    Up,
    /// A second press right after the first one.
    Twice,
}
#[derive(Clone)]
pub enum Act {
    /// It only knows that the pointer is there.
    None,
    /// Nothing under it is reached.
    Solid,
    /// When it is let go over the same place. 1 left, 2 middle, 3 right.
    Click(Click),
    Pull(Rc<dyn Fn(&mut Bar, Pull)>),
    /// The same, and it also answers the other buttons when they are let go.
    Both(Rc<dyn Fn(&mut Bar, Pull)>, Click),
}
#[derive(Clone)]
pub struct Hit {
    pub area: Rect,
    pub name: Name,
    pub act: Act,
    pub wheel: Option<Rc<dyn Fn(&mut Bar, bool, f64)>>,
    pub cursor: Cursor,
}
pub fn key(t: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}
/// What does nothing but follow a closure without arguments.
pub fn click(f: impl Fn(&mut Bar) + 'static) -> Click {
    Rc::new(move |b, button| if button == 1 { f(b) })
}

pub const GROUND: u32 = 0x0b0b0e;
pub const BLOCK: u32 = 0x1c1c21;
pub const ROW: u32 = 0x151519;
pub const WHITE: u32 = 0xffffff;
pub const DIM: u32 = 0x8b8b94;
pub const QUIET: u32 = 0x6b6b75;
pub const IDLE: u32 = 0xc4c4cc;

/// Blocks side by side: one with its own width, or its part of the room that is left.
#[derive(Clone, Copy, Debug)]
pub enum Cell {
    Own(i32),
    Share(f64),
}
pub fn cells(r: Rect, line: i32, all: &[Cell]) -> Vec<Rect> {
    let own: i32 = all.iter().map(|c| if let Cell::Own(w) = c { *w } else { 0 }).sum();
    let shares: f64 = all.iter().map(|c| if let Cell::Share(s) = c { *s } else { 0.0 }).sum();
    let left = (r.w - line * (all.len() as i32 - 1) - own).max(0) as f64;
    let (mut x, mut given, mut used) = (r.x, 0.0, 0);
    all.iter().map(|c| {
        let w = match c {
            Cell::Own(w) => *w,
            Cell::Share(s) => {
                given += s;
                let w = (left * given / shares).round() as i32 - used;
                used += w;
                w
            }
        };
        let p = rect(x, r.y, w, r.h);
        x += w + line;
        p
    }).collect()
}

pub struct Tool<'a> {
    pub sign: &'a str,
    /// Written instead of a sign.
    pub word: &'a str,
    pub size: f64,
    pub on: bool,
    pub badge: &'a str,
    pub ground: u32,
    pub idle: u32,
    /// Part of a larger block: no ground of its own.
    pub bare: bool,
    pub off: bool,
}
impl Default for Tool<'_> {
    fn default() -> Self {
        Tool { sign: "", word: "", size: 18.0, on: false, badge: "", ground: BLOCK, idle: IDLE, bare: false, off: false }
    }
}
pub struct Line<'a> {
    pub text: &'a str,
    pub sign: &'a str,
    pub icon: &'a str,
    pub value: &'a str,
    pub reserve: i32,
    /// 0 to 1: how pale the sign is.
    pub faint: f64,
    pub on: bool,
    pub middle: bool,
    /// The one that Enter takes.
    pub marked: bool,
    pub ground: u32,
    pub idle: u32,
}
impl Default for Line<'_> {
    fn default() -> Self {
        Line { text: "", sign: "", icon: "", value: "", reserve: 0, faint: 0.0, on: false, middle: false, marked: false, ground: ROW, idle: 0 }
    }
}
#[derive(Clone, Copy)]
pub struct Track {
    pub from: f64,
    pub to: f64,
    pub step: f64,
    /// What one notch of the wheel does.
    pub notch: f64,
    pub value: f64,
    pub fixed: bool,
    pub off: bool,
    pub ink: u32,
    pub ground: u32,
}
impl Default for Track {
    fn default() -> Self {
        Track { from: 0.0, to: 100.0, step: 1.0, notch: 5.0, value: 0.0, fixed: false, off: false, ink: 0xa5a5ae, ground: 0 }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub text: String,
    /// The caret, and where what is selected started.
    pub at: usize,
    pub from: usize,
}
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub sign: &'a str,
    pub hint: &'a str,
    pub hint_color: u32,
    pub ground: u32,
    pub size: f64,
    pub left: f64,
    pub kind: Kind,
    pub align: Align,
    pub secret: bool,
    /// On several lines when it is long.
    pub wrap: bool,
}
impl Default for Field<'_> {
    fn default() -> Self {
        Field { sign: "", hint: "", hint_color: DIM, ground: BLOCK, size: 14.0, left: 8.0, kind: Kind::Plain, align: Align::Left, secret: false, wrap: false }
    }
}

pub struct Ui<'a> {
    pub c: Canvas<'a>,
    pub hits: Vec<Hit>,
    pub bar: &'a Bar,
    pub gap: i32,
}
impl Ui<'_> {
    pub fn px(&self, v: f64) -> i32 {
        self.c.px(v)
    }
    // ---- What answers -------------------------------------------------------------------
    pub fn hit(&mut self, area: Rect, name: Name, act: Act) {
        self.hit_as(area, name, act, None, Cursor::Default)
    }
    pub fn hit_as(&mut self, area: Rect, name: Name, act: Act, wheel: Option<Rc<dyn Fn(&mut Bar, bool, f64)>>, cursor: Cursor) {
        let area = area.cut(&self.c.clip);
        if !area.empty() {
            self.hits.push(Hit { area, name, act, wheel, cursor })
        }
    }
    /// Is the pointer on it, or on something that is on it?
    pub fn over(&self, name: Name) -> bool {
        self.bar.over.names.contains(&name)
    }
    /// Is it the one that would answer?
    pub fn top(&self, name: Name) -> bool {
        self.bar.over.names.first() == Some(&name)
    }
    pub fn held(&self, name: Name) -> bool {
        self.bar.over.held.as_ref().is_some_and(|h| h.name == name)
    }
    pub fn pressed(&self, name: Name) -> bool {
        self.held(name) && self.top(name)
    }
    // ---- Blocks -------------------------------------------------------------------------
    pub fn tool(&mut self, r: Rect, name: Name, t: Tool, act: Click) {
        let (over, down) = (!t.off && self.top(name), self.pressed(name));
        let ground = if t.bare { faint(WHITE, if down { 41 } else if over || t.on { 20 } else { 0 }) } else { grey(if down { 0x3a3a42 } else if over || t.on { 0x2b2b33 } else { t.ground }) };
        self.c.fill(r, ground);
        let ink = grey(if t.off { 0x44444c } else if over || t.on { WHITE } else { t.idle });
        if !t.word.is_empty() {
            self.c.write_as(r, t.word, 12.0, Kind::Digits, ink, Align::Middle);
        } else if t.badge.is_empty() {
            self.c.sign(r, t.sign, t.size, ink)
        } else {
            // How many: always written the same way, right after the sign.
            let (side, wide, space) = (self.px(t.size), self.c.width(t.badge, 12.0, Kind::Digits), self.px(3.0));
            let x = r.x + (r.w - side - space - wide) / 2;
            self.c.sign(rect(x, r.y, side, r.h), t.sign, t.size, ink);
            self.c.write_as(rect(x + side + space, r.y, wide + 2, r.h), t.badge, 12.0, Kind::Digits, ink, Align::Left);
        }
        if !t.off {
            self.hit(r, name, Act::Click(act))
        }
    }
    /// A sign alone: it only brightens under the pointer.
    pub fn glyph(&mut self, r: Rect, name: Name, sign: &str, size: f64, idle: u32, act: Click) {
        let ink = if self.top(name) { 0xd4d4da } else { idle };
        self.c.sign(r, sign, size, grey(ink));
        self.hit(r, name, Act::Click(act))
    }
    pub fn line(&mut self, r: Rect, name: Name, l: Line, act: Click) {
        let over = self.over(name);
        let ground = if self.pressed(name) { 0x3a3a42 } else if l.on || l.marked { 0x2b2b33 } else if over { 0x212127 } else { l.ground };
        self.c.fill(r, grey(ground));
        if l.marked {
            let w = self.px(2.0);
            self.c.fill(rect(r.x, r.y, w, r.h), grey(WHITE))
        }
        let idle = if l.idle != 0 { l.idle } else if l.middle { 0xa5a5ae } else { IDLE };
        let ink = if l.on || over { WHITE } else { idle };
        let (m, sign) = (self.px(8.0), self.px(32.0));
        if !l.sign.is_empty() {
            self.c.sign(rect(r.x, r.y, sign, r.h), l.sign, 16.0, faint(ink, (255.0 * (1.0 - 0.75 * l.faint.clamp(0.0, 1.0))) as u32))
        } else if !l.icon.is_empty() {
            self.icon(rect(r.x + m, r.y, self.px(16.0), r.h), l.icon, 16.0, 255);
        }
        let mut right = r.right() - l.reserve;
        if !l.value.is_empty() {
            let w = self.c.width(l.value, 12.0, Kind::Digits).min(r.w / 2);
            right -= m + w;
            self.c.write_as(rect(right, r.y, w, r.h), l.value, 12.0, Kind::Digits, grey(QUIET), Align::Left);
        }
        let left = r.x + if !l.sign.is_empty() || !l.icon.is_empty() { sign } else if l.middle { 0 } else { m };
        self.c.write(rect(left, r.y, right - left, r.h), l.text, 12.0, grey(ink), if l.middle { Align::Middle } else { Align::Left });
        self.hit(r, name, Act::Click(act))
    }
    pub fn icon(&mut self, r: Rect, source: &str, size: f64, alpha: u8) -> bool {
        let side = self.px(size);
        let Some(i) = self.bar.icons.borrow_mut().get(&self.bar.mail, source, side, side) else { return false };
        self.c.image(&i, r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, alpha);
        true
    }
    pub fn tile(&mut self, r: Rect, name: Name, sign: &str, text: &str, on: bool, off: bool, act: Click) {
        let over = !off && self.top(name);
        self.c.fill(r, grey(if self.pressed(name) { 0x3a3a42 } else if on { 0x2b2b33 } else if over { 0x212127 } else { ROW }));
        let ink = grey(if off { 0x44444c } else if on || over { WHITE } else { 0xa5a5ae });
        let (y, h) = (self.px(8.0), self.px(20.0));
        self.c.sign(rect(r.x, r.y + y, r.w, h), sign, 18.0, ink);
        let (y, h) = (self.px(31.0), self.px(16.0));
        self.c.write(rect(r.x, r.y + y, r.w, h), text, 11.0, ink, Align::Middle);
        if !off {
            self.hit(r, name, Act::Click(act))
        }
    }
    /// The thin line that is the value itself. It wakes up under the pointer.
    fn level_line(&mut self, r: Rect, t: &Track, value: f64, awake: bool, ground: Color) {
        let h = self.px(if awake { 6.0 } else { 3.0 });
        let y = r.y + (r.h - h) / 2;
        self.c.fill(rect(r.x, y, r.w, h), ground);
        let part = ((value - t.from) / if t.to > t.from { t.to - t.from } else { 1.0 }).clamp(0.0, 1.0);
        self.c.fill(rect(r.x, y, (r.w as f64 * part).round() as i32, h), grey(if t.off { 0x4a4a53 } else if awake { WHITE } else { t.ink }))
    }
    /// The value as it is shown: the one that is being pulled, while it is.
    pub fn shown(&self, name: Name, value: f64) -> f64 {
        if self.held(name) { self.bar.over.value.unwrap_or(value) } else { value }
    }
    /// A thin line to pull along: the whole height answers. `set` hears each value, then the last one once it is let go.
    pub fn track(&mut self, r: Rect, name: Name, t: Track, set: Set) -> (f64, bool) {
        let (value, awake) = (self.shown(name, t.value), !t.fixed && (self.over(name) || self.held(name)));
        self.level_line(r, &t, value, awake, if t.ground == 0 { faint(WHITE, 31) } else { grey(t.ground) });
        if !t.fixed {
            self.pull_line(r, name, t, value, set)
        }
        (value, awake)
    }
    fn pull_line(&mut self, r: Rect, name: Name, t: Track, value: f64, set: Set) {
        let edge = self.px(3.0) as f64;
        // The whole left end is the lowest value, the whole right end the highest one.
        let pick = move |x: f64| (((t.from + ((x - r.x as f64 - edge) / (r.w as f64 - 2.0 * edge).max(1.0)).clamp(0.0, 1.0) * (t.to - t.from)) / t.step).round() * t.step).clamp(t.from, t.to);
        let wheel = set.clone();
        let pull = move |b: &mut Bar, p: Pull| match p {
            Pull::Down(x, _) | Pull::Move(x, _) => {
                let v = pick(x);
                if b.over.value != Some(v) {
                    b.over.value = Some(v);
                    set(b, v, false)
                }
            }
            Pull::Up => if let Some(v) = b.over.value.take() { set(b, v, true) },
            Pull::Twice => {}
        };
        self.hit_as(r, name, Act::Pull(Rc::new(pull)), Some(Rc::new(move |b, up, _| {
            let v = logic::stepped(value, up, t.notch).clamp(t.from, t.to);
            wheel(b, v, false);
            wheel(b, v, true)
        })), Cursor::Default)
    }
    /// A level always in sight: its sign, a line to pull along, its number. The wheel works anywhere on it.
    pub fn gauge(&mut self, r: Rect, name: Name, sign: &str, value: f64, off: bool, lit: bool, tap: Do, other: Do, set: Set) {
        self.c.fill(r, grey(BLOCK));
        let line: Name = (name.0, name.1 + 1);
        let awake = lit || self.over(name) || self.held(line);
        let (w, number) = (self.px(34.0), self.px(38.0));
        let roomy = r.w >= self.px(110.0);
        let (wheel, right) = (set.clone(), other.clone());
        self.hit_as(r, name, Act::Click(Rc::new(move |b, button| if button == 3 { right(b) })), Some(Rc::new(move |b, up, _| wheel(b, logic::stepped(value, up, 5.0).clamp(1.0, 100.0), true))), Cursor::Default);
        self.tool(rect(r.x, r.y, w, r.h), (name.0, name.1 + 2), Tool { sign, idle: if awake { 0xd4d4da } else { DIM }, bare: true, ..Tool::default() }, Rc::new(move |b, button| if button == 3 { other(b) } else { tap(b) }));
        let end = if roomy { number } else { self.px(10.0) };
        let t = Track { from: 1.0, value: value.max(1.0), off, ink: if lit { WHITE } else { 0xa5a5ae }, ..Track::default() };
        let (shown, _) = self.track(rect(r.x + w, r.y, r.w - w - end, r.h), line, t, set);
        if roomy {
            let m = self.px(9.0);
            self.c.write_as(rect(r.right() - number, r.y, number - m, r.h), &format!("{shown:.0}"), 11.0, Kind::Digits, grey(if off { 0x55555e } else if awake { 0xd4d4da } else { DIM }), Align::Right);
        }
    }
    pub fn caption(&mut self, r: Rect, text: &str) {
        let m = self.px(8.0);
        self.c.write(rect(r.x + m, r.y, r.w - 2 * m, r.h), text, 11.0, grey(DIM), Align::Left);
    }
    /// The name of a line of settings, after its sign.
    pub fn label(&mut self, r: Rect, sign: &str, text: &str, named: bool) {
        self.c.fill(r, grey(ROW));
        let w = if sign.is_empty() { 0 } else { self.px(32.0) };
        self.c.sign(rect(r.x, r.y, w, r.h), sign, 16.0, grey(IDLE));
        if named {
            self.c.write(rect(r.x + w, r.y, r.w - w, r.h), text, 12.0, grey(IDLE), Align::Left);
        }
    }

    // ---- Fields -------------------------------------------------------------------------
    /// Says how high the text is.
    pub fn field(&mut self, r: Rect, name: &'static str, f: Field) -> i32 {
        self.c.fill(r, grey(f.ground));
        let line = self.px(36.0).min(r.h);
        if !f.sign.is_empty() {
            let (x, w) = (self.px(9.0), self.px(18.0));
            self.c.sign(rect(r.x + x, r.y, w, line), f.sign, 16.0, grey(0xa5a5ae))
        }
        let (left, m) = (self.px(f.left), self.px(8.0));
        let inner = rect(r.x + left, r.y, r.w - left - m, r.h);
        let empty = Edit::default();
        let bar = self.bar;
        let e = bar.pages.fields.get(name).unwrap_or(&empty);
        let on = bar.pages.active == Some(name);
        let style = self.c.style(f.size, f.kind);
        let shown = if f.secret { "•".repeat(e.text.chars().count()) } else { e.text.clone() };
        let lines = wrapped(self.c.text, &shown, style, inner.w, f.wrap && on);
        let (up, down) = self.c.text.heights(style);
        let tall = (up + down).ceil() as i32;
        let all = tall * lines.len() as i32;
        self.hit_as(r, ("field", key(name)), Act::Pull(Rc::new(move |b, p| b.field_pull(name, inner, style, f.wrap, f.secret, f.align, p))), None, Cursor::Text);
        if e.text.is_empty() {
            self.c.write_as(inner, f.hint, f.size, f.kind, grey(f.hint_color), f.align);
        }
        let (at, from) = if f.secret { (secret(&e.text, e.at), secret(&e.text, e.from)) } else { (e.at, e.from) };
        // Every line, moved so that the caret is always in sight.
        let mut y = r.y + ((r.h - all) / 2).max(0);
        if all > r.h {
            let own = lines.iter().rposition(|l| at >= l.0).unwrap_or(0) as i32;
            y -= ((own + 2) * tall).min(all).saturating_sub(r.h).max(0)
        }
        for (a, b) in &lines {
            let run = self.c.text.run(&shown[*a..*b], style);
            let x = inner.x as f32 + place(&run, inner.w, f.align, at.checked_sub(*a).filter(|at| on && *at <= b - a).map(|at| run.caret(at)));
            let (lo, hi) = (at.min(from).max(*a), at.max(from).min(*b));
            let clip = rect(inner.x, r.y, inner.w, r.h);
            if on && lo < hi {
                let (p, q) = (x + run.caret(lo - a), x + run.caret(hi - a));
                self.c.fill(rect(p.min(q) as i32, y, (q - p).abs().ceil() as i32, tall).cut(&clip), grey(0x4a4a53))
            }
            self.c.line(clip, &run, x, (y as f32 + up).round(), grey(WHITE), 0, usize::MAX);
            if on && at >= *a && (at < *b || at == *b && (*b == shown.len() || !lines.iter().any(|l| l.0 == *b))) {
                let w = self.px(1.0).max(1);
                let cx = (x + run.caret(at - a)).round() as i32;
                self.c.fill(rect(cx.min(r.right() - w), y, w, tall).cut(&r), grey(WHITE))
            }
            y += tall
        }
        all
    }
}
/// How high a text is on several lines.
pub fn field_tall(text: &mut Text, t: &str, style: Style, w: i32) -> i32 {
    let (up, down) = text.heights(style);
    (up + down).ceil() as i32 * wrapped(text, t, style, w, true).len() as i32
}
fn secret(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].chars().count() * "•".len()
}
/// Where a line starts, from the left of its field: a long one goes on beyond it, and the caret stays in sight.
fn place(run: &crate::screen::text::Run, w: i32, align: Align, caret: Option<f32>) -> f32 {
    let w = w as f32;
    if run.width <= w {
        return match align { Align::Left => 0.0, Align::Middle => (w - run.width) / 2.0, Align::Right => w - run.width };
    }
    match caret { Some(c) if c > w - 2.0 => -(c - w + 2.0).min(run.width - w + 2.0), _ => 0.0 }
}
/// The lines of a text cut anywhere, as pieces of it.
fn wrapped(text: &mut Text, t: &str, style: Style, w: i32, wrap: bool) -> Vec<(usize, usize)> {
    if !wrap {
        return vec![(0, t.len())];
    }
    let (mut out, mut from) = (Vec::new(), 0);
    loop {
        let run = text.run(&t[from..], style);
        if run.width <= w as f32 || out.len() > 40 {
            out.push((from, t.len()));
            return out;
        }
        let n = run.letters.iter().position(|l| l.x > w as f32).unwrap_or(run.letters.len());
        let mut to = from + run.letters.get(n.saturating_sub(1)).map_or(1, |l| l.at as usize).max(1);
        while !t.is_char_boundary(to) {
            to += 1
        }
        out.push((from, to));
        from = to
    }
}
impl Bar {
    #[allow(clippy::too_many_arguments)]
    fn field_pull(&mut self, name: &'static str, r: Rect, style: Style, wrap: bool, hide: bool, align: Align, p: Pull) {
        let (x, y, first) = match p { Pull::Down(x, y) => (x, y, true), Pull::Move(x, y) => (x, y, false), Pull::Twice => return self.pages.whole(name), Pull::Up => return };
        if first && self.pages.active != Some(name) {
            return self.field_taken(name);
        }
        let Some(e) = self.pages.fields.get(name) else { return };
        let mut text = self.text.borrow_mut();
        let shown = if hide { "•".repeat(e.text.chars().count()) } else { e.text.clone() };
        let lines = wrapped(&mut text, &shown, style, r.w, wrap);
        let (up, down) = text.heights(style);
        let tall = (up + down).ceil() as f64;
        let n = (((y - r.y as f64 - ((r.h as f64 - tall * lines.len() as f64) / 2.0).max(0.0)) / tall).floor().max(0.0) as usize).min(lines.len() - 1);
        let (a, b) = lines[n];
        let run = text.run(&shown[a..b], style);
        let own = if hide { secret(&e.text, e.at) } else { e.at };
        let left = place(&run, r.w, align, own.checked_sub(a).filter(|o| *o <= b - a).map(|o| run.caret(o)));
        let mut at = a + run.byte((x - r.x as f64) as f32 - left);
        if hide {
            at = e.text.char_indices().nth(at / "•".len()).map_or(e.text.len(), |c| c.0)
        }
        drop(text);
        let e = self.pages.fields.get_mut(name).unwrap();
        e.at = at;
        if first {
            e.from = at
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_side_by_side_fill_their_line() {
        let r = cells(rect(0, 0, 301, 40), 1, &[Cell::Share(1.0), Cell::Share(1.0), Cell::Own(36), Cell::Share(1.0)]);
        assert_eq!(r.last().unwrap().right(), 301);
        assert!(r.windows(2).all(|p| p[1].x == p[0].right() + 1));
        assert_eq!(r[2].w, 36)
    }
}
