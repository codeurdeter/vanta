//! Pictures, in shades of grey like everything else in the bar. They are read in a thread, once for each size.
use super::bar::Bar;
use super::core::Mail;
use super::draw::Image;
use super::session::Raw;
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;

const PLAIN: &str = "application-x-executable";
#[derive(Default)]
pub struct Icons {
    known: HashMap<(String, i32, i32), Option<Rc<Image>>>,
    last: u64,
}
impl Icons {
    /// `source`: the name of an icon, a file, or a picture written as data. None: not there yet, or not at all.
    pub fn get(&mut self, mail: &Mail<Bar>, source: &str, w: i32, h: i32) -> Option<Rc<Image>> {
        if source.is_empty() || w <= 0 || h <= 0 {
            return None;
        }
        let key = (source.to_string(), w, h);
        if let Some(i) = self.known.get(&key) {
            return i.clone();
        }
        // (what is copied and what is written come and go)
        if self.known.len() > 400 {
            self.known.clear()
        }
        self.known.insert(key.clone(), None);
        let name = key.0.clone();
        mail.job(move || load(&name, w, h), move |b, found| b.icons.borrow_mut().put(key, found));
        None
    }
    pub fn raw(&mut self, name: &str, raw: &Raw, w: i32, h: i32) -> Option<Rc<Image>> {
        let key = (name.to_string(), w, h);
        if !self.known.contains_key(&key) {
            let found = image::RgbaImage::from_raw(raw.w as u32, raw.h as u32, raw.data.clone()).map(|i| fit(i, w, h));
            self.put(key.clone(), found)
        }
        self.known.get(&key).cloned().flatten()
    }
    fn put(&mut self, key: (String, i32, i32), found: Option<Vec<u32>>) {
        self.last += 1;
        let one = found.map(|data| Rc::new(Image { w: key.1, h: key.2, data, mark: self.last }));
        self.known.insert(key, one);
    }
}

fn load(source: &str, w: i32, h: i32) -> Option<Vec<u32>> {
    if let Some(rest) = source.strip_prefix("data:image/") {
        return read(&base64(rest.split_once(";base64,")?.1)?, w, h);
    }
    let file = match source.strip_prefix("file://") {
        Some(f) => PathBuf::from(f),
        None if source.starts_with('/') => PathBuf::from(source),
        // Nothing is ever fetched.
        None if source.contains("://") => return None,
        None => named(source.strip_prefix('?').unwrap_or(source)).or_else(|| if source.starts_with('?') { None } else { named(PLAIN) })?,
    };
    if std::fs::metadata(&file).ok()?.len() > 32 << 20 {
        return None;
    }
    read(&std::fs::read(file).ok()?, w, h)
}
fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut held, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for b in text.bytes() {
        let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => break, b'\n' | b'\r' => continue, _ => return None };
        held = held << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8)
        }
    }
    Some(out)
}
fn read(data: &[u8], w: i32, h: i32) -> Option<Vec<u32>> {
    let head = &data[..data.len().min(512)];
    if head.starts_with(&[0x1f, 0x8b]) || String::from_utf8_lossy(head).trim_start_matches('\u{feff}').trim_start().starts_with('<') {
        let tree = usvg::Tree::from_data(data, &usvg::Options::default()).ok()?;
        let mut map = tiny_skia::Pixmap::new(w as u32, h as u32)?;
        let size = tree.size();
        let s = (w as f32 / size.width()).min(h as f32 / size.height());
        let to = tiny_skia::Transform::from_scale(s, s).post_translate((w as f32 - size.width() * s) / 2.0, (h as f32 - size.height() * s) / 2.0);
        resvg::render(&tree, to, &mut map.as_mut());
        return Some(map.pixels().iter().map(|p| dull(p.red(), p.green(), p.blue(), p.alpha())).collect());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut most = image::Limits::default();
    (most.max_image_width, most.max_image_height, most.max_alloc) = (Some(10_000), Some(10_000), Some(256 << 20));
    reader.limits(most);
    Some(fit(reader.decode().ok()?.into_rgba8(), w, h))
}
/// Made smaller, whole, its transparency counted in; on the left when it is less wide than its place.
fn fit(mut i: image::RgbaImage, w: i32, h: i32) -> Vec<u32> {
    for p in i.pixels_mut() {
        let a = p.0[3] as u32;
        (0..3).for_each(|n| p.0[n] = (p.0[n] as u32 * a / 255) as u8)
    }
    let s = (w as f32 / i.width() as f32).min(h as f32 / i.height() as f32);
    let (iw, ih) = (((i.width() as f32 * s).round() as i32).clamp(1, w), ((i.height() as f32 * s).round() as i32).clamp(1, h));
    let small = image::imageops::resize(&i, iw as u32, ih as u32, image::imageops::FilterType::Triangle);
    let (left, top) = (if w > 2 * h { 0 } else { (w - iw) / 2 }, (h - ih) / 2);
    let mut out = vec![0u32; (w * h) as usize];
    for (x, y, p) in small.enumerate_pixels() {
        out[((y as i32 + top) * w + x as i32 + left) as usize] = dull(p.0[0], p.0[1], p.0[2], p.0[3])
    }
    out
}
/// A shade of grey, a little lighter and with a little more contrast, so that dark icons are seen on the dark bar.
fn dull(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let part = a as f32 / 255.0;
    let light = (r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) / 255.0;
    let v = (((light - part / 2.0) * 1.1 + part / 2.0 + part * 0.08).clamp(0.0, part) * 255.0).round() as u32;
    (a as u32) << 24 | v << 16 | v << 8 | v
}

// ---- Icons by their name -------------------------------------------------------------------------
struct Theme {
    root: PathBuf,
    /// Each folder and the size of what it holds.
    folders: Vec<(String, i32)>,
}
fn themes() -> &'static [Theme] {
    static ALL: OnceLock<Vec<Theme>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut roots: Vec<PathBuf> = super::apps::shares().into_iter().map(|d| d.join("icons")).collect();
        roots.insert(0, PathBuf::from(crate::env("HOME").unwrap_or_default()).join(".icons"));
        let (mut out, mut done) = (Vec::new(), Vec::new());
        let mut left = std::collections::VecDeque::from([crate::env("QS_ICON_THEME").or_else(|| crate::env("VANTA_ICONS")).unwrap_or_else(|| "Papirus".into()), "hicolor".into(), "Adwaita".into()]);
        while let Some(name) = left.pop_front() {
            if done.contains(&name) || name.contains('/') {
                continue;
            }
            let files: Vec<(PathBuf, String)> = roots.iter().map(|r| r.join(&name)).filter_map(|r| std::fs::read_to_string(r.join("index.theme")).ok().map(|t| (r, t))).collect();
            for (n, (root, text)) in files.iter().enumerate() {
                let (mut section, mut size, mut folders) = ("", 0, Vec::new());
                let mut keep = |section: &str, size: i32| if size > 0 && section != "Icon Theme" { folders.push((section.to_string(), size)) };
                for l in text.lines().map(str::trim) {
                    if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                        keep(section, size);
                        (section, size) = (s, 0)
                    } else if let Some(v) = l.strip_prefix("Size=") {
                        size = v.parse().unwrap_or(0)
                    } else if l == "Type=Scalable" && size > 0 {
                        size = 32
                    } else if let Some(v) = l.strip_prefix("Inherits=").filter(|_| n == 0) {
                        // Before the last two, that everything falls back to.
                        v.split(',').enumerate().for_each(|(at, t)| left.insert(at.min(left.len()), t.trim().to_string()))
                    }
                }
                keep(section, size);
                // Those made for this size first.
                folders.sort_by_key(|f| if f.1 >= 32 { f.1 - 32 } else { 1000 - f.1 });
                out.push(Theme { root: root.clone(), folders })
            }
            // (a folder without its list still follows the usual one)
            done.push(name)
        }
        out
    })
}
fn named(name: &str) -> Option<PathBuf> {
    if name.contains('/') || name.starts_with('.') {
        return None;
    }
    // (a name may be more precise than the theme: "a-b-c", then "a-b")
    let mut name = name.strip_suffix(".png").or(name.strip_suffix(".svg")).unwrap_or(name);
    loop {
        for t in themes() {
            for (f, _) in &t.folders {
                for e in ["svg", "png"] {
                    let file = t.root.join(f).join(format!("{name}.{e}"));
                    if file.exists() {
                        return Some(file);
                    }
                }
            }
        }
        for d in super::apps::shares() {
            for e in ["svg", "png"] {
                let file = d.join("pixmaps").join(format!("{name}.{e}"));
                if file.exists() {
                    return Some(file);
                }
            }
        }
        name = &name[..name.rfind('-')?]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn written_pictures_are_read() {
        assert_eq!(base64("aGVs\nbG8=").unwrap(), b"hello");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#fff"/></svg>"##;
        let px = read(svg, 4, 4).unwrap();
        assert!(px.iter().all(|p| *p == 0xffffffff));
        assert!(load("https://example.org/a.png", 4, 4).is_none())
    }
}
