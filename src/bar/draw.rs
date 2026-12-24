//! What is on a surface, as a list of simple things; only the parts that differ from the last picture are painted.
use super::text::{Kind, Run, Style, Text};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// In whole pixels of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64 && y >= self.y as f64 && x < self.right() as f64 && y < self.bottom() as f64
    }
    pub fn cut(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0), (self.bottom().min(o.bottom()) - y).max(0))
    }
    pub fn empty(&self) -> bool { self.w <= 0 || self.h <= 0 }
    pub fn inner(&self, by: i32) -> Rect { rect(self.x + by, self.y + by, self.w - 2 * by, self.h - 2 * by) }
}
/// 0xAARRGGBB, not multiplied.
pub type Color = u32;
pub const fn grey(rgb: u32) -> Color {
    0xff00_0000 | rgb
}
pub const fn faint(rgb: u32, alpha: u32) -> Color {
    alpha << 24 | rgb
}
/// A picture in shades of grey, already at its size: transparency and light for each point, multiplied.
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u32>,
    pub mark: u64,
}
#[derive(Clone)]
pub enum Shape {
    Fill(Color),
    Text { run: Rc<Run>, x: f32, y: f32, color: Color, from: usize, to: usize },
    Image { image: Rc<Image>, x: i32, y: i32, alpha: u8 },
}
#[derive(Clone)]
pub struct Thing {
    /// Where it may be seen.
    pub area: Rect,
    pub shape: Shape,
}
impl Thing {
    fn mark(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        self.area.hash(&mut h);
        match &self.shape {
            Shape::Fill(c) => (1, c).hash(&mut h),
            Shape::Text { run, x, y, color, from, to } => (3, run.mark, x.to_bits(), y.to_bits(), color, from, to).hash(&mut h),
            Shape::Image { image, x, y, alpha } => (4, image.mark, x, y, alpha).hash(&mut h),
        }
        h.finish()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Middle,
    Right,
}
/// The list of a surface while it is being made.
pub struct Canvas<'a> {
    pub things: Vec<Thing>,
    pub clip: Rect,
    pub text: &'a mut Text,
    pub scale: f64,
    /// Blocks that reach this column go on to that one: what is left of a point at the right of a surface.
    pub reach: (i32, i32),
}
impl Canvas<'_> {
    /// From points to whole pixels of the screen.
    pub fn px(&self, v: f64) -> i32 { (v * self.scale).round() as i32 }
    pub fn add(&mut self, area: Rect, shape: Shape) {
        let area = area.cut(&self.clip);
        if !area.empty() {
            self.things.push(Thing { area, shape })
        }
    }
    pub fn fill(&mut self, mut r: Rect, color: Color) {
        if color >> 24 != 0 {
            let (clip, more) = (self.clip, self.reach.1 - self.reach.0);
            if r.w > 0 && r.right() == self.reach.0 {
                r.w += more;
                if clip.right() == self.reach.0 { self.clip.w += more }
            }
            self.add(r, Shape::Fill(color));
            self.clip = clip
        }
    }
    pub fn border(&mut self, r: Rect, wide: i32, color: Color) {
        self.fill(rect(r.x, r.y, r.w, wide), color);
        self.fill(rect(r.x, r.bottom() - wide, r.w, wide), color);
        self.fill(rect(r.x, r.y + wide, wide, r.h - 2 * wide), color);
        self.fill(rect(r.right() - wide, r.y + wide, wide, r.h - 2 * wide), color)
    }
    pub fn style(&self, size: f64, kind: Kind) -> Style {
        Style { size: (size * self.scale) as f32, kind }
    }
    pub fn width(&mut self, text: &str, size: f64, kind: Kind) -> i32 {
        let style = self.style(size, kind);
        self.text.run(text, style).width.ceil() as i32
    }
    /// One line of text in the middle of the height of `r`, cut with "…" when it is too long. Says how wide it is.
    pub fn write(&mut self, r: Rect, text: &str, size: f64, color: Color, align: Align) -> i32 {
        self.write_as(r, text, size, Kind::Plain, color, align)
    }
    pub fn write_as(&mut self, r: Rect, text: &str, size: f64, kind: Kind, color: Color, align: Align) -> i32 {
        if text.is_empty() || r.w <= 0 {
            return 0;
        }
        let style = self.style(size, kind);
        let run = self.text.run(text, style);
        let (up, down) = self.text.heights(style);
        let y = (r.y as f32 + (r.h as f32 - up - down) / 2.0 + up).round();
        let wide = run.width.ceil() as i32;
        if wide <= r.w {
            let x = match align { Align::Left => r.x, Align::Middle => r.x + (r.w - wide) / 2, Align::Right => r.right() - wide };
            self.line(r, &run, x as f32, y, color, 0, usize::MAX);
            return wide;
        }
        let dots = self.text.run("…", style);
        let room = r.w as f32 - dots.width;
        // (letters of a script that goes to the left are in the order of the screen: cut there too)
        let n = run.letters.iter().position(|l| run.letters.iter().find(|n| n.x > l.x).map_or(run.width, |n| n.x) > room).unwrap_or(0);
        let mut end = run.letters.get(n).map_or(0.0, |l| l.x);
        let mut n = n;
        while n > 0 && text.get(run.letters[n - 1].at as usize..).is_some_and(|t| t.starts_with(' ')) {
            n -= 1;
            end = run.letters[n].x
        }
        self.line(r, &run, r.x as f32, y, color, 0, n);
        self.line(r, &dots, r.x as f32 + end, y, color, 0, usize::MAX);
        r.w
    }
    pub fn line(&mut self, clip: Rect, run: &Rc<Run>, x: f32, y: f32, color: Color, from: usize, to: usize) {
        let to = to.min(run.letters.len());
        // Some letters go a little further than their own place.
        let more = (run.style.size * 0.3) as i32;
        let area = rect(x as i32 - more, y as i32 - (run.style.size * 1.3) as i32, run.width as i32 + 2 * more + 1, (run.style.size * 1.8) as i32);
        self.add(area.cut(&rect(clip.x - 1, clip.y, clip.w + 2, clip.h)), Shape::Text { run: run.clone(), x, y, color, from, to })
    }
    /// An icon of the font of the bar, in the middle of `r`.
    pub fn sign(&mut self, r: Rect, name: &str, size: f64, color: Color) {
        let Some(c) = super::signs::at(name) else { return };
        let style = self.style(size, Kind::Sign);
        let run = self.text.run(c.encode_utf8(&mut [0; 4]), style);
        let side = style.size.round() as i32;
        let (x, y) = (r.x + (r.w - side) / 2, r.y + (r.h - side) / 2);
        let (up, down) = self.text.heights(style);
        let base = y as f32 + (side as f32 - up - down) / 2.0 + up;
        self.line(rect(x - 2, y - 2, side + 4, side + 4), &run, x as f32 + (side as f32 - run.width) / 2.0, base.round(), color, 0, 1)
    }
    pub fn image(&mut self, image: &Rc<Image>, x: i32, y: i32, alpha: u8) {
        self.add(rect(x, y, image.w, image.h), Shape::Image { image: image.clone(), x, y, alpha })
    }
    /// A text on several lines, `most` of them; says how high it is. Nothing is drawn when `r.h` is 0.
    pub fn paragraph(&mut self, r: Rect, text: &str, size: f64, kind: Kind, color: Color, most: usize) -> i32 {
        let style = self.style(size, kind);
        let (up, down) = self.text.heights(style);
        let tall = (up + down).ceil() as i32;
        let mut y = r.y;
        let mut lines = 0;
        for part in text.split('\n') {
            let mut rest = part;
            loop {
                let run = self.text.run(rest, style);
                let cut = self.cut(rest, &run, r.w);
                lines += 1;
                let last = lines == most && (cut < rest.len() || part.len() < text.len());
                if r.h > 0 {
                    let line = rect(r.x, y, r.w, tall);
                    if last { self.write_as(line, rest, size, kind, color, Align::Left); } else { self.write_as(line, rest[..cut].trim_end(), size, kind, color, Align::Left); }
                }
                y += tall;
                if lines == most {
                    return y - r.y;
                }
                rest = rest[cut..].trim_start();
                if rest.is_empty() {
                    break;
                }
            }
        }
        y - r.y
    }
    /// How much of the text holds in this width, whole words when it can be.
    pub fn cut(&mut self, text: &str, run: &Run, wide: i32) -> usize {
        if run.width <= wide as f32 {
            return text.len();
        }
        let over = run.letters.iter().position(|l| l.x > 0.0 && run.letters.iter().find(|n| n.x > l.x).map_or(run.width, |n| n.x) > wide as f32);
        let mut at = over.map_or(text.len(), |n| run.letters[n].at as usize).max(1);
        while !text.is_char_boundary(at) {
            at += 1
        }
        match text[..at].rfind(' ') { Some(space) if space > 0 && at < text.len() => space + 1, _ => at }
    }
}

const ACROSS: i32 = 160;
const DOWN: i32 = 12;
/// What a buffer shows, tile by tile.
#[derive(Clone, Default)]
pub struct Shown {
    size: (i32, i32),
    tiles: Vec<u64>,
}
/// The parts of the surface that change with these things, whole tiles.
pub fn changes(shown: &mut Shown, size: (i32, i32), things: &[Thing]) -> Vec<Rect> {
    let (cols, rows) = ((size.0 + ACROSS - 1) / ACROSS, (size.1 + DOWN - 1) / DOWN);
    let mut now = vec![0u64; (cols * rows) as usize];
    for t in things {
        let mark = t.mark();
        for y in t.area.y / DOWN..=((t.area.bottom() - 1) / DOWN).min(rows - 1) {
            for x in t.area.x / ACROSS..=((t.area.right() - 1) / ACROSS).min(cols - 1) {
                let n = &mut now[(y * cols + x) as usize];
                *n = (n.rotate_left(5) ^ mark).wrapping_mul(0x517c_c1b7_2722_0a95)
            }
        }
    }
    let fresh = shown.size != size || shown.tiles.len() != now.len();
    let mut out: Vec<Rect> = Vec::new();
    for y in 0..rows {
        let differs = |x: i32| fresh || shown.tiles[(y * cols + x) as usize] != now[(y * cols + x) as usize];
        let (Some(a), Some(b)) = ((0..cols).find(|x| differs(*x)), (0..cols).rfind(|x| differs(*x))) else { continue };
        let r = rect(a * ACROSS, y * DOWN, (b - a + 1) * ACROSS, DOWN).cut(&rect(0, 0, size.0, size.1));
        match out.last_mut() {
            Some(l) if l.bottom() == r.y && l.x == r.x && l.w == r.w => l.h += r.h,
            _ => out.push(r),
        }
    }
    *shown = Shown { size, tiles: now };
    out
}

/// Paints these things in this part of a picture of `size`.
pub fn paint(px: &mut [u32], size: (i32, i32), part: &Rect, things: &[Thing], text: &mut Text) {
    let stride = size.0 as usize;
    let line = |y: i32, x: i32, w: i32| { let from = y as usize * stride + x as usize; from..from + w as usize };
    // Under a block that covers all of this part nothing is seen.
    let from = things.iter().rposition(|t| matches!(t.shape, Shape::Fill(c) if c >> 24 == 255) && t.area.cut(part) == *part);
    if from.is_none() {
        (part.y..part.bottom()).for_each(|y| px[line(y, part.x, part.w)].fill(0))
    }
    for t in &things[from.unwrap_or(0)..] {
        let a = t.area.cut(part);
        if a.empty() {
            continue;
        }
        match &t.shape {
            Shape::Fill(c) if c >> 24 == 255 => (a.y..a.bottom()).for_each(|y| px[line(y, a.x, a.w)].fill(*c)),
            Shape::Fill(c) => {
                let over = multiplied(*c, 255);
                (a.y..a.bottom()).for_each(|y| px[line(y, a.x, a.w)].iter_mut().for_each(|p| *p = blend(*p, over)))
            }
            Shape::Text { run, x, y, color, from, to } => {
                for l in &run.letters[*from.min(to)..*to] {
                    let (lx, ly, sub) = Text::place(l, *x, *y);
                    if lx > a.right() + run.style.size as i32 || lx + 3 * (run.style.size as i32) < a.x {
                        continue;
                    }
                    let Some(p) = text.picture(l, run.style, sub) else { continue };
                    let own = rect(lx + p.left, ly - p.top, p.w, p.h);
                    let seen = own.cut(&a);
                    if seen.empty() {
                        continue;
                    }
                    for y in seen.y..seen.bottom() {
                        let at = ((y - own.y) * p.w + seen.x - own.x) as usize;
                        let to = &mut px[line(y, seen.x, seen.w)];
                        if p.color {
                            for (to, c) in to.iter_mut().zip(p.data[at * 4..].chunks_exact(4)) {
                                *to = blend(*to, multiplied(u32::from_be_bytes([c[3], c[0], c[1], c[2]]), 255))
                            }
                        } else {
                            for (to, c) in to.iter_mut().zip(&p.data[at..]) {
                                match c {
                                    0 => {}
                                    255 if color >> 24 == 255 => *to = *color,
                                    c => *to = blend(*to, multiplied(*color, *c as u32)),
                                }
                            }
                        }
                    }
                }
            }
            Shape::Image { image, x, y, alpha } => {
                for row in a.y..a.bottom() {
                    let at = ((row - y) * image.w + a.x - x) as usize;
                    for (to, c) in px[line(row, a.x, a.w)].iter_mut().zip(&image.data[at..]) {
                        *to = blend(*to, if *alpha == 255 { *c } else { scaled(*c, *alpha as u32) })
                    }
                }
            }
        }
    }
}
/// A color times `by` of 255, transparency included.
fn scaled(c: u32, by: u32) -> u32 {
    let two = |v: u32| { let t = (v & 0x00ff_00ff) * by + 0x0080_0080; ((t + ((t >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff };
    two(c) | two(c >> 8) << 8
}
fn multiplied(c: Color, by: u32) -> u32 {
    let a = ((c >> 24) * by + 127) / 255;
    scaled(c | 0xff00_0000, a)
}
fn blend(under: u32, over: u32) -> u32 {
    over + scaled(under, 255 - (over >> 24))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_differs_is_painted() {
        let one = |x, c| Thing { area: rect(x, 30, 20, 5), shape: Shape::Fill(grey(c)) };
        let mut shown = Shown::default();
        assert_eq!(changes(&mut shown, (400, 60), &[one(0, 1)]), [rect(0, 0, 400, 60)]);
        assert_eq!(changes(&mut shown, (400, 60), &[one(0, 1)]), []);
        assert_eq!(changes(&mut shown, (400, 60), &[one(0, 1), one(330, 1)]), [rect(320, 24, 80, 12)]);
        assert_eq!(changes(&mut shown, (400, 60), &[one(330, 1), one(0, 2)]), [rect(0, 24, 160, 12)]);
    }
    #[test]
    fn colors_are_laid_over_each_other() {
        assert_eq!(blend(grey(0x204060), multiplied(faint(0xffffff, 0), 255)), grey(0x204060));
        assert_eq!(blend(grey(0), multiplied(faint(0xffffff, 128), 255)), grey(0x808080));
        assert_eq!(multiplied(grey(0x123456), 255), grey(0x123456));
    }
}
