//! Letters: which font has them, where each one goes, and their pictures. Everything is kept once made, so that writing a line
//! again costs next to nothing.
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::rc::Rc;
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::shape::{Direction, ShapeContext};
use swash::text::Script;
use swash::zeno::Format;
use swash::{CacheKey, FontRef};

/// How a text is written: its height in pixels of the screen, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub size: f32,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Plain,
    Bold,
    /// Digits that all have the same width.
    Digits,
    Mono,
    Sign,
}
struct Font {
    data: &'static [u8],
    offset: u32,
    key: CacheKey,
}
impl Font {
    fn get(&self) -> FontRef<'static> {
        FontRef { data: self.data, offset: self.offset, key: self.key }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    font: u16,
    id: u16,
    pub x: f32,
    y: f32,
    /// Where it comes from in the text.
    pub at: u32,
}
#[derive(Debug)]
pub struct Run {
    pub letters: Vec<Letter>,
    pub width: f32,
    pub style: Style,
    /// Tells two texts apart.
    pub mark: u64,
    pub len: usize,
}
impl Run {
    /// Where the caret is before this byte of the text.
    pub fn caret(&self, at: usize) -> f32 {
        self.letters.iter().find(|l| l.at as usize >= at).map_or(self.width, |l| l.x)
    }
    /// The byte of the text that is the nearest to this point.
    pub fn byte(&self, x: f32) -> usize {
        let mut last = (0.0, 0);
        for (px, at) in self.letters.iter().map(|l| (l.x, l.at as usize)).chain([(self.width, self.len)]) {
            if at != last.1 || at == 0 {
                if x < (last.0 + px) / 2.0 {
                    return last.1;
                }
                last = (px, at)
            }
        }
        self.len
    }
}
pub struct Picture {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub color: bool,
    pub data: Vec<u8>,
}
type Seen<T> = (T, u32);
pub struct Text {
    fonts: Vec<Font>,
    /// The font of each kind, and those that have the letters the first one lacks.
    own: [Option<u16>; 5],
    tall: [Option<(f32, f32)>; 5],
    files: HashMap<(String, u32), u16>,
    others: HashMap<char, Option<u16>>,
    /// Letters no known font has yet: looked for beside, never while drawing.
    pub missing: Vec<char>,
    shape: ShapeContext,
    scale: ScaleContext,
    runs: HashMap<u64, Seen<Rc<Run>>>,
    pictures: HashMap<(u16, u16, u32, u8, bool), Seen<Option<Rc<Picture>>>>,
    turn: u32,
    mono: bool,
    /// Someone has to look for it.
    pub asks_mono: bool,
}

fn open(path: &str) -> Option<&'static [u8]> {
    let f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len() as usize;
    // Fonts stay for the whole life of the bar, and their memory is shared with the other programs.
    unsafe {
        let p = rustix::mm::mmap(std::ptr::null_mut(), len, rustix::mm::ProtFlags::READ, rustix::mm::MapFlags::PRIVATE, &f, 0).ok()?;
        Some(std::slice::from_raw_parts(p as *const u8, len))
    }
}
/// The font whose letters all have the same width.
pub fn mono() -> Option<(String, u32)> {
    ask_system("monospace")
}
/// The font the system gives for these words, as a file and a place in it.
pub fn ask_system(words: &str) -> Option<(String, u32)> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}\n%{index}", words]).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (file, index) = text.split_once('\n')?;
    Some((file.into(), index.trim().parse::<u32>().unwrap_or(0) & 0xffff)).filter(|f| Path::new(&f.0).is_file())
}
/// The font for a letter that the usual one lacks: the one in colour first for the small pictures.
pub fn font_for(c: char) -> Option<(String, u32)> {
    let picture = matches!(c as u32, 0x2600..=0x27bf | 0x2b00..=0x2bff | 0x1f000..=0x1faff);
    let ask = |family: &str| ask_system(&format!("{family}:charset={:x}", c as u32));
    picture.then(|| ask("emoji")).flatten().or_else(|| ask("sans"))
}
fn rtl(s: Script) -> bool {
    matches!(s, Script::Arabic | Script::Hebrew | Script::Syriac | Script::Thaana | Script::Nko)
}
fn joins(c: char) -> bool {
    matches!(c, '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{20e3}')
}

impl Text {
    /// `signs`: the font of the icons.
    pub fn new(signs: &'static [u8]) -> Self {
        let mut t = Text { fonts: Vec::new(), own: [None; 5], tall: [None; 5], files: HashMap::new(), others: HashMap::new(), missing: Vec::new(), shape: ShapeContext::new(), scale: ScaleContext::new(), runs: HashMap::new(), pictures: HashMap::new(), turn: 0, mono: false, asks_mono: false };
        t.own[Kind::Sign as usize] = t.add(signs, 0);
        let usual = "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf";
        let plain = ask_system("sans").or_else(|| Path::new(usual).is_file().then(|| (usual.into(), 0)));
        let plain = plain.and_then(|f| t.load(&f));
        for k in [Kind::Plain, Kind::Bold, Kind::Digits, Kind::Mono] {
            t.own[k as usize] = plain
        }
        t
    }
    fn add(&mut self, data: &'static [u8], index: usize) -> Option<u16> {
        let f = FontRef::from_index(data, index)?;
        self.fonts.push(Font { data, offset: f.offset, key: f.key });
        Some(self.fonts.len() as u16 - 1)
    }
    fn load(&mut self, file: &(String, u32)) -> Option<u16> {
        if let Some(f) = self.files.get(file) {
            return Some(*f);
        }
        let f = open(&file.0).and_then(|d| self.add(d, file.1 as usize))?;
        self.files.insert(file.clone(), f);
        Some(f)
    }
    /// The font with equal widths, only once something needs it: asked for beside, the usual one until then.
    pub fn mono_is(&mut self, file: Option<(String, u32)>) {
        if let Some(f) = file.and_then(|f| self.load(&f)) {
            (self.own[Kind::Mono as usize], self.tall[Kind::Mono as usize]) = (Some(f), None);
            self.runs.clear()
        }
    }
    /// The answer for a letter that was missing.
    pub fn found(&mut self, c: char, file: Option<(String, u32)>) {
        let font = file.and_then(|f| self.load(&f)).filter(|f| self.fonts[*f as usize].get().charmap().map(c) != 0);
        self.others.insert(c, font);
        self.runs.clear()
    }
    fn font_of(&mut self, own: u16, c: char, last: u16) -> u16 {
        let has = |f: u16| self.fonts[f as usize].get().charmap().map(c) != 0;
        if joins(c) || c.is_control() || c.is_whitespace() && last != own {
            return last;
        }
        if has(own) {
            return own;
        }
        match self.others.get(&c) {
            Some(f) => f.unwrap_or(own),
            None => {
                self.others.insert(c, None);
                self.missing.push(c);
                own
            }
        }
    }

    pub fn run(&mut self, text: &str, style: Style) -> Rc<Run> {
        if style.kind == Kind::Mono && !std::mem::replace(&mut self.mono, true) { self.asks_mono = true }
        let mut h = std::hash::DefaultHasher::new();
        (text, style.size.to_bits(), style.kind).hash(&mut h);
        let mark = h.finish();
        if let Some(r) = self.runs.get_mut(&mark) {
            r.1 = self.turn;
            return r.0.clone();
        }
        let run = Rc::new(self.write(text, style, mark));
        self.runs.insert(mark, (run.clone(), self.turn));
        run
    }
    fn write(&mut self, text: &str, style: Style, mark: u64) -> Run {
        use swash::text::Codepoint;
        let mut run = Run { letters: Vec::with_capacity(text.len()), width: 0.0, style, mark, len: text.len() };
        let Some(own) = self.own[style.kind as usize] else { return run };
        // Pieces of one font and one script.
        let mut parts: Vec<(usize, usize, u16, Script)> = Vec::new();
        for (i, c) in text.char_indices() {
            let (last, before) = parts.last().map_or((own, Script::Latin), |p| (p.2, p.3));
            let font = self.font_of(own, c, last);
            let script = match c.script() { Script::Common | Script::Inherited | Script::Unknown => before, s => s };
            let end = i + c.len_utf8();
            match parts.last_mut() {
                Some(p) if p.2 == font && p.3 == script => p.1 = end,
                _ => parts.push((i, end, font, script)),
            }
        }
        for (from, to, font, script) in parts {
            let f = self.fonts[font as usize].get();
            let weight = if style.kind == Kind::Bold { 600.0 } else { 400.0 };
            let digits = [("tnum", (style.kind == Kind::Digits) as u16)];
            let direction = if rtl(script) { Direction::RightToLeft } else { Direction::LeftToRight };
            let mut s = self.shape.builder(f).script(script).direction(direction).size(style.size).variations([("wght", weight)]).features(digits).build();
            s.add_str(&text[from..to]);
            let mut clusters: Vec<(u32, Vec<Letter>, f32)> = Vec::new();
            s.shape_with(|c| {
                let (mut x, at) = (0.0, from as u32 + c.source.start);
                let letters = c.glyphs.iter().map(|g| { let l = Letter { font, id: g.id, x: x + g.x, y: g.y, at }; x += g.advance; l }).collect();
                clusters.push((at, letters, x))
            });
            if rtl(script) {
                clusters.sort_by_key(|c| std::cmp::Reverse(c.0))
            }
            for (_, letters, w) in clusters {
                let x = run.width;
                run.letters.extend(letters.into_iter().map(|l| Letter { x: l.x + x, ..l }));
                run.width += w
            }
        }
        run
    }
    /// Above and below the line on which letters stand, for a text of this size.
    pub fn heights(&mut self, style: Style) -> (f32, f32) {
        let Some(own) = self.own[style.kind as usize] else { return (style.size, 0.0) };
        // (for a size of 1: they grow with it)
        let (up, down) = *self.tall[style.kind as usize].get_or_insert_with(|| {
            let m = self.fonts[own as usize].get().metrics(&[]).scale(1.0);
            (m.ascent, m.descent)
        });
        (up * style.size, down * style.size)
    }

    /// The picture of a letter, `part` quarters of a pixel further to the right.
    pub fn picture(&mut self, l: &Letter, style: Style, part: u8) -> Option<Rc<Picture>> {
        let bold = style.kind == Kind::Bold;
        let key = (l.font, l.id, style.size.to_bits(), part, bold);
        if let Some(p) = self.pictures.get_mut(&key) {
            p.1 = self.turn;
            return p.0.clone();
        }
        let f = self.fonts[l.font as usize].get();
        let mut scaler = self.scale.builder(f).size(style.size).hint(false).variations([("wght", if bold { 600.0f32 } else { 400.0 })]).build();
        let made = Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]).format(Format::Alpha).offset(swash::zeno::Vector::new(part as f32 / 4.0, 0.0)).render(&mut scaler, l.id);
        let made = made.filter(|i| i.placement.width > 0).map(|i| {
            let (w, h) = (i.placement.width as i32, i.placement.height as i32);
            Rc::new(Picture { left: i.placement.left, top: i.placement.top, w, h, color: i.content == Content::Color, data: i.data })
        });
        self.pictures.insert(key, (made.clone(), self.turn));
        made
    }
    pub fn place(l: &Letter, x: f32, y: f32) -> (i32, i32, u8) {
        let at = x + l.x;
        let (whole, part) = (at.floor(), ((at - at.floor()) * 4.0) as u8);
        (whole as i32, (y - l.y).round() as i32, part.min(3))
    }

    /// Once per picture of the bar: what has not been used for a while goes away.
    pub fn next(&mut self) {
        self.turn = self.turn.wrapping_add(1);
        if self.turn % 512 == 0 {
            let old = |t: u32| self.turn.wrapping_sub(t) > 1024;
            if self.runs.len() > 2000 { self.runs.retain(|_, r| !old(r.1)) }
            if self.pictures.len() > 6000 { self.pictures.retain(|_, p| !old(p.1)) }
        }
    }
}
