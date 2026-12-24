//! Background icons of old X11 programs, Windows games among them: they ask for a place in a "tray" window. This
//! gives them one that is never seen, and passes their picture to the bar and its clicks back to them.
//! Programs of today announce their icon by themselves (StatusNotifierItem), the bar reads it directly.
use crate::tell;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use x11rb::connection::Connection;
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT as _DEPTH, CURRENT_TIME, NONE};

const SIZE: u16 = 32;
type Failure = Box<dyn std::error::Error>;

#[derive(Default, Clone)]
pub struct Tray(Arc<Mutex<Option<Arc<Host>>>>);

struct Host {
    conn: RustConnection,
    root: Window,
    icons: Mutex<HashMap<Window, Icon>>,
}
struct Icon {
    frame: Window,
    name: String,
    picture: String,
}

/// The X server starts with the first program that needs it. The tray must never be that program.
pub fn x11_runs() -> bool {
    let Ok(all) = std::fs::read_dir("/proc") else { return false };
    all.flatten().any(|p| std::fs::read_to_string(p.path().join("comm")).is_ok_and(|name| name.trim() == "Xwayland"))
}

impl Tray {
    pub fn start(&self) {
        if self.0.lock().unwrap().is_some() {
            return;
        }
        let (conn, screen) = match x11rb::connect(None) {
            Ok(c) => c,
            Err(e) => return eprintln!("tray: {e}"),
        };
        let host = Arc::new(Host { root: conn.setup().roots[screen].root, conn, icons: Default::default() });
        *self.0.lock().unwrap() = Some(host.clone());
        let place = self.0.clone();
        std::thread::spawn(move || {
            if let Err(e) = host.run(screen) {
                eprintln!("tray: {e}");
            }
            *place.lock().unwrap() = None;
            tell(json!({"tray": []}));
        });
    }
    pub fn click(&self, id: u32, button: u8, x: i16, y: i16, times: i64) {
        let host = self.0.lock().unwrap().clone();
        if let Some(host) = host {
            let _ = host.click(id, button, x, y, times);
        }
    }
}

impl Host {
    fn atom(&self, name: &str) -> Result<Atom, Failure> {
        Ok(self.conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    fn run(self: &Arc<Self>, screen: usize) -> Result<(), Failure> {
        let (c, root) = (&self.conn, self.root);
        let selection = self.atom(&format!("_NET_SYSTEM_TRAY_S{screen}"))?;
        // Another tray is already there.
        if c.get_selection_owner(selection)?.reply()?.owner != NONE {
            return Ok(());
        }
        c.composite_query_version(0, 4)?.reply()?;
        c.damage_query_version(1, 1)?.reply()?;
        let (dock, manager, xembed, visual_atom) = (self.atom("_NET_SYSTEM_TRAY_OPCODE")?, self.atom("MANAGER")?, self.atom("_XEMBED")?, self.atom("_NET_SYSTEM_TRAY_VISUAL")?);
        // Pictures with transparency need a visual of their own.
        let visual = c.setup().roots[screen].allowed_depths.iter().find(|d| d.depth == 32).and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR)).map(|v| v.visual_id).ok_or("no transparent visual")?;
        let colors = c.generate_id()?;
        c.create_colormap(ColormapAlloc::NONE, colors, root, visual)?;
        let owner = c.generate_id()?;
        c.create_window(_DEPTH as u8, owner, root, -9, -9, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new())?;
        c.change_property32(PropMode::REPLACE, owner, visual_atom, AtomEnum::VISUALID, &[visual])?;
        c.set_selection_owner(owner, selection, CURRENT_TIME)?;
        c.send_event(false, root, EventMask::STRUCTURE_NOTIFY, ClientMessageEvent::new(32, root, manager, [CURRENT_TIME, selection, owner, 0, 0]))?;
        c.flush()?;
        loop {
            let mut next = Some(c.wait_for_event()?);
            let (mut changed, mut dirty) = (false, Vec::new());
            while let Some(event) = next {
                match event {
                    Event::ClientMessage(m) if m.type_ == dock && m.data.as_data32()[1] == 0 => {
                        let icon = m.data.as_data32()[2];
                        match self.dock(icon, owner, visual, colors, xembed) {
                            Ok(()) => {
                                changed = true;
                                self.settle(icon)
                            }
                            Err(e) => eprintln!("tray: {e:?}"),
                        }
                    }
                    Event::DamageNotify(d) => {
                        c.damage_subtract(d.damage, NONE, NONE)?;
                        if !dirty.contains(&d.drawable) {
                            dirty.push(d.drawable)
                        }
                    }
                    Event::PropertyNotify(p) if self.icons.lock().unwrap().contains_key(&p.window) => dirty.push(p.window),
                    Event::DestroyNotify(d) => changed |= self.leave(d.window),
                    Event::ReparentNotify(r) => {
                        let ours = self.icons.lock().unwrap().get(&r.window).is_some_and(|i| i.frame == r.parent);
                        if !ours {
                            changed |= self.leave(r.window)
                        }
                    }
                    Event::SelectionClear(s) if s.selection == selection => return Ok(()),
                    _ => {}
                }
                next = c.poll_for_event()?;
                // A picture is drawn in several steps.
                if next.is_none() && !dirty.is_empty() && !changed {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    next = c.poll_for_event()?;
                }
            }
            for icon in dirty {
                changed |= self.look(icon).unwrap_or(false)
            }
            c.flush()?;
            if changed {
                self.show()
            }
        }
    }

    fn dock(&self, icon: Window, owner: Window, visual: Visualid, colors: Colormap, xembed: Atom) -> Result<(), Failure> {
        let c = &self.conn;
        let frame = c.generate_id()?;
        // Without a background nothing is ever drawn in it: the compositor never hears of it.
        let look = CreateWindowAux::new().border_pixel(0).colormap(colors).override_redirect(1);
        c.create_window(32, frame, self.root, -200, -200, SIZE, SIZE, 0, WindowClass::INPUT_OUTPUT, visual, &look)?;
        c.change_window_attributes(icon, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE))?.check()?;
        c.reparent_window(icon, frame, 0, 0)?.check()?;
        // Its picture is kept apart and never drawn on the screen.
        c.composite_redirect_window(icon, Redirect::MANUAL)?.check()?;
        c.configure_window(icon, &ConfigureWindowAux::new().x(0).y(0).width(SIZE as u32).height(SIZE as u32))?;
        c.map_window(frame)?;
        c.map_window(icon)?;
        // It only draws where it has something to show: the rest must start transparent.
        c.change_window_attributes(icon, &ChangeWindowAttributesAux::new().background_pixel(0))?;
        c.clear_area(true, icon, 0, 0, 0, 0)?;
        c.send_event(false, icon, EventMask::NO_EVENT, ClientMessageEvent::new(32, icon, xembed, [CURRENT_TIME, 0, 0, owner, 0]))?;
        let damage = c.generate_id()?;
        c.damage_create(damage, icon, ReportLevel::NON_EMPTY)?;
        self.icons.lock().unwrap().insert(icon, Icon { frame, name: String::new(), picture: String::new() });
        Ok(())
    }

    /// The first pictures of a program are often a blank one: it is read again when the program has had time to draw.
    fn settle(self: &Arc<Self>, icon: Window) {
        let host = self.clone();
        std::thread::spawn(move || {
            for wait in [150, 600, 2500] {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                if host.look(icon).unwrap_or(false) {
                    host.show()
                }
            }
        });
    }

    fn leave(&self, icon: Window) -> bool {
        let Some(old) = self.icons.lock().unwrap().remove(&icon) else { return false };
        let _ = self.conn.destroy_window(old.frame);
        true
    }

    /// Reads its name and its picture again. True when something is different.
    fn look(&self, icon: Window) -> Result<bool, Failure> {
        let c = &self.conn;
        let text = |atom: Atom| -> Result<String, Failure> {
            let p = c.get_property(false, icon, atom, AtomEnum::ANY, 0, 256)?.reply()?;
            Ok(String::from_utf8_lossy(&p.value).trim_matches('\0').replace('\0', "\n"))
        };
        let mut name = text(self.atom("_NET_WM_NAME")?)?;
        if name.is_empty() {
            name = text(AtomEnum::WM_NAME.into())?
        }
        if name.is_empty() {
            name = text(AtomEnum::WM_CLASS.into())?.lines().last().unwrap_or("").to_string()
        }
        let pixmap = c.generate_id()?;
        c.composite_name_window_pixmap(icon, pixmap)?.check()?;
        let g = c.get_geometry(pixmap)?.reply()?;
        let image = c.get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, g.width, g.height, !0)?.reply();
        c.free_pixmap(pixmap)?;
        let image = image?;
        // Blue, green, red and transparency, already multiplied by it.
        let mut rgba = Vec::with_capacity(image.data.len());
        for p in image.data.chunks_exact(4) {
            let a = if image.depth == 32 { p[3] } else { 255 };
            let plain = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a as u32).min(255) as u8 };
            rgba.extend([plain(p[2]), plain(p[1]), plain(p[0]), a]);
        }
        let picture = match trim(g.width as usize, &rgba) {
            Some((side, seen)) => format!("data:image/png;base64,{}", base64(&png(side, side, &seen))),
            None => String::new(),
        };
        let mut icons = self.icons.lock().unwrap();
        let Some(i) = icons.get_mut(&icon) else { return Ok(false) };
        if i.name == name && (i.picture == picture || picture.is_empty()) {
            return Ok(false);
        }
        i.name = name;
        if !picture.is_empty() {
            i.picture = picture
        }
        Ok(true)
    }

    fn show(&self) {
        let icons = self.icons.lock().unwrap();
        let mut all: Vec<_> = icons.iter().collect();
        all.sort_by_key(|(id, _)| **id);
        tell(json!({"tray": all.iter().map(|(id, i)| json!({"id": id, "name": i.name, "icon": i.picture})).collect::<Vec<_>>()}))
    }

    fn click(&self, icon: Window, button: u8, x: i16, y: i16, times: i64) -> Result<(), Failure> {
        let c = &self.conn;
        if !self.icons.lock().unwrap().contains_key(&icon) {
            return Ok(());
        }
        let half = SIZE as i16 / 2;
        for _ in 0..times {
            let mut event = ButtonPressEvent { response_type: BUTTON_PRESS_EVENT, detail: button, sequence: 0, time: CURRENT_TIME, root: self.root, event: icon, child: NONE, root_x: x, root_y: y, event_x: half, event_y: half, state: KeyButMask::default(), same_screen: true };
            c.send_event(false, icon, EventMask::BUTTON_PRESS, event)?;
            event.response_type = BUTTON_RELEASE_EVENT;
            event.state = KeyButMask::from(128u16 << button.clamp(1, 5));
            c.send_event(false, icon, EventMask::BUTTON_RELEASE, event)?;
        }
        Ok(c.flush()?)
    }
}

/// The part that is not empty, in the middle of a square. Many programs draw a small icon in a large place.
fn trim(w: usize, rgba: &[u8]) -> Option<(u32, Vec<u8>)> {
    let seen: Vec<(usize, usize)> = rgba.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 8).map(|(i, _)| (i % w, i / w)).collect();
    let (left, right) = (seen.iter().map(|p| p.0).min()?, seen.iter().map(|p| p.0).max()?);
    let (top, bottom) = (seen.iter().map(|p| p.1).min()?, seen.iter().map(|p| p.1).max()?);
    let (wide, high) = (right - left + 1, bottom - top + 1);
    let side = wide.max(high);
    let (dx, dy) = ((side - wide) / 2, (side - high) / 2);
    let mut out = vec![0; side * side * 4];
    for y in 0..high {
        let (from, to) = (((top + y) * w + left) * 4, ((dy + y) * side + dx) * 4);
        out[to..to + wide * 4].copy_from_slice(&rgba[from..from + wide * 4]);
    }
    Some((side as u32, out))
}

/// A picture without compression: these are 4 kB at most.
fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let crc = |parts: &[&[u8]]| {
        !parts.iter().flat_map(|p| p.iter()).fold(!0u32, |mut c, b| {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }
            }
            c
        })
    };
    let mut raw = Vec::new();
    for line in rgba.chunks_exact(w as usize * 4) {
        raw.push(0);
        raw.extend(line)
    }
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw {
        a = (a + *v as u32) % 65521;
        b = (b + a) % 65521
    }
    let mut data = vec![0x78, 1];
    let last = raw.chunks(65535).count();
    for (n, part) in raw.chunks(65535).enumerate() {
        data.push((n + 1 == last) as u8);
        data.extend((part.len() as u16).to_le_bytes());
        data.extend((!(part.len() as u16)).to_le_bytes());
        data.extend(part)
    }
    data.extend((b << 16 | a).to_be_bytes());
    let mut head = Vec::new();
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [(b"IHDR", &head), (b"IDAT", &data), (b"IEND", &Vec::new())] {
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(body);
        out.extend(crc(&[kind, body]).to_be_bytes())
    }
    out
}

fn base64(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    data.chunks(3).flat_map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).map(move |i| if i > c.len() { '=' } else { SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char })
    }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pictures_are_real_ones() {
        assert_eq!(super::base64(b"Vanta"), "VmFudGE=");
        assert_eq!(super::base64(b"abc"), "YWJj");
        let p = super::png(2, 1, &[255, 0, 0, 255, 0, 255, 0, 128]);
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[p.len() - 8..], b"IEND\xaeB`\x82");
    }
    #[test]
    fn empty_edges_go_away() {
        let mut picture = vec![0; 4 * 4 * 4];
        picture[(4 + 2) * 4..(4 + 3) * 4].fill(255);
        picture[(8 + 2) * 4..(8 + 3) * 4].fill(255);
        let (side, seen) = super::trim(4, &picture).unwrap();
        assert_eq!((side, seen.len(), seen[3], seen[7]), (2, 16, 255, 0));
        assert!(super::trim(4, &[0; 64]).is_none());
    }
}
