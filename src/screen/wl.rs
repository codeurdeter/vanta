//! The screen, the pointer and the keyboard, straight from the compositor. Surfaces are told what they should be; only what
//! differs is sent.
use super::draw::{changes, paint, rect, Rect, Shown, Thing};
use super::text::Text;
use std::collections::HashMap;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1 as shape_device, wp_cursor_shape_manager_v1 as shape_manager};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1 as scale_manager, wp_fractional_scale_v1 as scale_one};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1 as output_manager, zxdg_output_v1 as output_one};
use wayland_protocols_hyprland::focus_grab::v1::client::{hyprland_focus_grab_manager_v1 as grab_manager, hyprland_focus_grab_v1 as grab_one};
use wayland_protocols_hyprland::global_shortcuts::v1::client::{hyprland_global_shortcut_v1 as shortcut_one, hyprland_global_shortcuts_manager_v1 as shortcut_manager};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1 as layer_shell, zwlr_layer_surface_v1 as layer_one};
use xkbcommon::xkb;

pub use layer_one::KeyboardInteractivity as Keys;
pub use layer_shell::Layer;
pub use shape_device::Shape as Cursor;
pub use xkb::Keysym;

/// Which surface: its kind, and its number among those of that kind.
pub type Id = (&'static str, u8);
/// What a surface should be. Sizes in points; 0 takes the whole screen in that direction.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub layer: Layer,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub keys: Keys,
    /// Room taken from the windows; -1: over everything, and none.
    pub exclusive: i32,
    /// Where the pointer is answered; none: everywhere.
    pub input: Option<Vec<Rect>>,
    pub screen: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}
#[derive(Clone, Debug)]
pub enum Event {
    /// The surface has another size or scale, or may draw again.
    Draw,
    Move { on: Id, x: f64, y: f64 },
    Leave(Id),
    /// 1 left, 2 middle, 3 right.
    Button { on: Id, button: u8, down: bool, x: f64, y: f64 },
    Wheel { on: Id, up: bool, by: f64 },
    Key { sym: Keysym, text: String, mods: Mods },
    Shortcut { name: String, down: bool },
    /// Something else was clicked while the keyboard was held.
    Cleared,
    Screens,
    Gone,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Width in millimetres and in dots.
    pub wide: (f64, f64),
}
struct Output {
    global: u32,
    own: wl_output::WlOutput,
    logical: Option<output_one::ZxdgOutputV1>,
    screen: Screen,
}
struct Buffer {
    own: wl_buffer::WlBuffer,
    pool: wl_shm_pool::WlShmPool,
    map: *mut u32,
    /// All the memory there is, and what a picture of this size takes of it.
    room: usize,
    used: usize,
    len: usize,
    size: (i32, i32),
    busy: bool,
    shown: Shown,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        self.own.destroy();
        self.pool.destroy();
        unsafe {
            let _ = rustix::mm::munmap(self.map.cast(), self.room);
        }
    }
}
impl Buffer {
    /// A picture of another size in the same memory.
    fn fit(&mut self, size: (i32, i32), qh: &QueueHandle<Inner>, id: Id) {
        if self.size != size {
            self.own.destroy();
            self.own = self.pool.create_buffer(0, size.0, size.1, size.0 * 4, wl_shm::Format::Argb8888, qh, id);
            (self.size, self.len, self.shown) = (size, (size.0 * size.1 * 4) as usize, Shown::default());
            self.used = self.used.max(self.len);
            // What a very wide bar took goes back.
            if self.used > 4 << 20 && self.used > self.len * 2 {
                let from = self.len.next_multiple_of(4096);
                let _ = unsafe { rustix::mm::madvise(self.map.byte_add(from).cast(), self.used - from, rustix::mm::Advice::LinuxRemove) };
                self.used = self.len
            }
        }
    }
}
struct Surface {
    own: wl_surface::WlSurface,
    layer: layer_one::ZwlrLayerSurfaceV1,
    view: wp_viewport::WpViewport,
    fraction: Option<scale_one::WpFractionalScaleV1>,
    spec: Spec,
    size: (i32, i32),
    scale: f64,
    ready: bool,
    buffers: Vec<Buffer>,
    /// What is on the screen now.
    last: Shown,
    /// Waits for the screen before the next picture.
    waiting: Option<Instant>,
    /// Bytes its largest picture may take: that room is kept from the start.
    most: usize,
    /// Pictures given since the screen last took one.
    sent: u8,
    late: bool,
}
impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(f) = &self.fraction {
            f.destroy()
        }
        self.view.destroy();
        self.layer.destroy();
        self.own.destroy()
    }
}
struct Typing {
    state: xkb::State,
    compose: Option<xkb::compose::State>,
}
pub struct Inner {
    qh: QueueHandle<Inner>,
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    shell: layer_shell::ZwlrLayerShellV1,
    viewports: wp_viewporter::WpViewporter,
    scales: Option<scale_manager::WpFractionalScaleManagerV1>,
    logical: Option<output_manager::ZxdgOutputManagerV1>,
    shapes: Option<shape_manager::WpCursorShapeManagerV1>,
    shortcuts: Option<shortcut_manager::HyprlandGlobalShortcutsManagerV1>,
    grabs: Option<grab_manager::HyprlandFocusGrabManagerV1>,
    grab: Option<(grab_one::HyprlandFocusGrabV1, Vec<Id>)>,
    outputs: Vec<Output>,
    surfaces: HashMap<Id, Surface>,
    events: Vec<Event>,
    pointer: Option<(wl_pointer::WlPointer, Option<shape_device::WpCursorShapeDeviceV1>)>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    over: Option<Id>,
    at: (f64, f64),
    entered: u32,
    cursor: Option<Cursor>,
    wheel: f64,
    notches: i32,
    typing: Option<Typing>,
    maps: Maps,
    /// For the measures: milliseconds spent to get memory, then to paint, since the last time they were read.
    pub spent: (f64, f64),
    /// Delay before a key repeats, and between two of them.
    pace: (u32, u32),
    held: Option<(xkb::Keycode, Instant)>,
}
pub struct Wl {
    pub conn: Connection,
    queue: EventQueue<Inner>,
    pub inner: Inner,
}

impl Wl {
    pub fn open() -> Result<Wl, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("Wayland: {e}"))?;
        let (globals, mut queue) = registry_queue_init::<Inner>(&conn).map_err(|e| format!("Wayland: {e}"))?;
        let qh = queue.handle();
        let need = |e: wayland_client::globals::BindError| format!("The compositor lacks something: {e}");
        let seat: wl_seat::WlSeat = globals.bind(&qh, 5..=8, ()).map_err(need)?;
        let mut inner = Inner {
            compositor: globals.bind(&qh, 4..=6, ()).map_err(need)?,
            shm: globals.bind(&qh, 1..=1, ()).map_err(need)?,
            shell: globals.bind(&qh, 4..=5, ()).map_err(need)?,
            viewports: globals.bind(&qh, 1..=1, ()).map_err(need)?,
            scales: globals.bind(&qh, 1..=1, ()).ok(),
            logical: globals.bind(&qh, 1..=3, ()).ok(),
            shapes: globals.bind(&qh, 1..=1, ()).ok(),
            shortcuts: globals.bind(&qh, 1..=1, ()).ok(),
            grabs: globals.bind(&qh, 1..=1, ()).ok(),
            grab: None,
            outputs: Vec::new(),
            surfaces: HashMap::new(),
            events: Vec::new(),
            pointer: None,
            keyboard: None,
            over: None,
            at: (0.0, 0.0),
            entered: 0,
            cursor: None,
            wheel: 0.0,
            notches: 0,
            typing: None,
            maps: Maps::default(),
            spent: (0.0, 0.0),
            pace: (400, 33),
            held: None,
            qh: qh.clone(),
        };
        let _ = seat;
        for g in globals.contents().clone_list() {
            if g.interface == "wl_output" {
                inner.add_output(globals.registry(), g.name, g.version)
            }
        }
        for _ in 0..2 {
            queue.roundtrip(&mut inner).map_err(|e| format!("Wayland: {e}"))?;
        }
        Ok(Wl { conn, queue, inner })
    }
    /// What has already arrived, then what is on the line when `read` says that there is something.
    pub fn listen(&mut self, read: bool) -> Vec<Event> {
        let mut ok = self.queue.dispatch_pending(&mut self.inner).is_ok();
        if read && ok {
            if let Some(guard) = self.queue.prepare_read() {
                ok = match guard.read() {
                    Err(wayland_client::backend::WaylandError::Io(e)) => e.kind() == std::io::ErrorKind::WouldBlock,
                    r => r.is_ok(),
                }
            }
            ok = ok && self.queue.dispatch_pending(&mut self.inner).is_ok()
        }
        if !ok {
            self.inner.events.push(Event::Gone)
        }
        std::mem::take(&mut self.inner.events)
    }
    pub fn flush(&self) {
        let _ = self.conn.flush();
    }
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.queue.as_fd()
    }
}

impl Inner {
    fn add_output(&mut self, registry: &wl_registry::WlRegistry, global: u32, version: u32) {
        let own: wl_output::WlOutput = registry.bind(global, version.min(4), &self.qh, global);
        let logical = self.logical.as_ref().map(|m| m.get_xdg_output(&own, &self.qh, global));
        self.outputs.push(Output { global, own, logical, screen: Screen::default() })
    }
    pub fn screens(&self) -> Vec<Screen> {
        self.outputs.iter().map(|o| o.screen.clone()).filter(|s| s.w > 0.0).collect()
    }
    pub fn register(&self, names: &[String]) {
        if let Some(m) = &self.shortcuts {
            for n in names {
                m.register_shortcut(n.clone(), "vanta".into(), String::new(), String::new(), &self.qh, n.clone());
            }
        }
    }
    /// Size in dots and scale of a surface, once the compositor has given its place.
    pub fn size(&self, id: Id) -> Option<((i32, i32), f64)> {
        let s = self.surfaces.get(&id).filter(|s| s.ready && s.size.0 > 0 && s.size.1 > 0)?;
        Some((dots(s.size, s.scale), s.scale))
    }

    /// Makes, changes or removes a surface.
    pub fn set(&mut self, id: Id, spec: Option<&Spec>) {
        let Some(spec) = spec else {
            if self.over == Some(id) {
                self.over = None
            }
            self.surfaces.remove(&id);
            return;
        };
        if self.surfaces.get(&id).is_some_and(|s| s.spec.screen != spec.screen) {
            self.surfaces.remove(&id);
        }
        let fresh = !self.surfaces.contains_key(&id);
        if fresh {
            let output = self.outputs.iter().find(|o| o.screen.name == spec.screen).or(self.outputs.first()).map(|o| &o.own);
            let own = self.compositor.create_surface(&self.qh, id);
            let name = if id.0 == "vanta" { "vanta".to_string() } else { format!("vanta-{}", id.0) };
            let layer = self.shell.get_layer_surface(&own, output, spec.layer, name, &self.qh, id);
            let view = self.viewports.get_viewport(&own, &self.qh, ());
            let fraction = self.scales.as_ref().map(|m| m.get_fractional_scale(&own, &self.qh, id));
            let scale = self.surfaces.values().map(|s| s.scale).next().unwrap_or(1.0);
            self.surfaces.insert(id, Surface { own, layer, view, fraction, spec: spec.clone(), size: (0, 0), scale, ready: false, buffers: Vec::new(), last: Shown::default(), waiting: None, sent: 0, most: 0, late: false });
        }
        let s = self.surfaces.get_mut(&id).unwrap();
        let was = std::mem::replace(&mut s.spec, spec.clone());
        if !fresh && was == *spec {
            return;
        }
        let changed = |f: fn(&Spec) -> i32| fresh || f(&was) != f(spec);
        if changed(|s| s.w) || changed(|s| s.h) {
            use layer_one::Anchor;
            let mut a = Anchor::Top | Anchor::Left;
            if spec.w == 0 { a |= Anchor::Right }
            if spec.h == 0 { a |= Anchor::Bottom }
            s.layer.set_anchor(a);
            s.layer.set_size(spec.w as u32, spec.h as u32)
        }
        if changed(|s| s.x) || changed(|s| s.y) {
            s.layer.set_margin(spec.y, 0, 0, spec.x)
        }
        if changed(|s| s.exclusive) {
            s.layer.set_exclusive_zone(spec.exclusive)
        }
        if fresh || was.keys != spec.keys {
            s.layer.set_keyboard_interactivity(spec.keys)
        }
        if !fresh && was.layer != spec.layer {
            s.layer.set_layer(spec.layer)
        }
        if fresh || was.input != spec.input {
            match &spec.input {
                None => s.own.set_input_region(None),
                Some(parts) => {
                    let region = self.compositor.create_region(&self.qh, ());
                    parts.iter().for_each(|r| region.add(r.x, r.y, r.w, r.h));
                    s.own.set_input_region(Some(&region));
                    region.destroy()
                }
            }
        }
        // A size that is given is known at once: the next picture already has it.
        if !fresh && (was.w != spec.w || was.h != spec.h) {
            if spec.w > 0 { s.size.0 = spec.w }
            if spec.h > 0 { s.size.1 = spec.h }
            self.events.push(Event::Draw)
        }
        s.own.commit()
    }

    /// Shows these things. Nothing is sent when they are already there. False: not now, `Draw` will tell when.
    pub fn show(&mut self, id: Id, things: &[Thing], text: &mut Text) -> bool {
        let Some(s) = self.surfaces.get_mut(&id).filter(|s| s.ready && s.size.0 > 0 && s.size.1 > 0) else { return false };
        // What changes just after a picture can still be on the same image of the screen: a second one is given at once, no more.
        if s.sent > 1 && s.waiting.is_some_and(|t| t.elapsed() < Duration::from_millis(40)) {
            s.late = true;
            return false;
        }
        let size = dots(s.size, s.scale);
        if id == ("vanta", 0) && s.most == 0 {
            let whole = self.outputs.iter().map(|o| dots((o.screen.w as i32, o.screen.h as i32), s.scale)).map(|d| (d.0 * d.1 * 4) as usize).max().unwrap_or(0);
            s.most = whole
        }
        // Those of another size are given the new one: while an edge is pulled the memory stays the same.
        let len = (size.0 * size.1 * 4) as usize;
        s.buffers.retain(|b| b.busy || b.room >= len);
        let from = Instant::now();
        let free = match s.buffers.iter().position(|b| !b.busy && b.size == size).or_else(|| s.buffers.iter().position(|b| !b.busy)) {
            Some(n) => {
                s.buffers[n].fit(size, &self.qh, id);
                n
            }
            None if s.buffers.len() < 4 => match buffer(&self.shm, &self.qh, id, size, s.most) {
                Ok(b) => {
                    s.buffers.push(b);
                    s.buffers.len() - 1
                }
                Err(e) => {
                    eprintln!("picture: {e}");
                    return false;
                }
            },
            None => {
                s.late = true;
                return false;
            }
        };
        self.spent.0 += from.elapsed().as_secs_f64() * 1e3;
        s.late = false;
        let damage = changes(&mut s.last, size, things);
        if damage.is_empty() {
            return true;
        }
        let b = &mut s.buffers[free];
        let px = unsafe { std::slice::from_raw_parts_mut(b.map, b.len / 4) };
        let from = Instant::now();
        for part in changes(&mut b.shown, size, things) {
            paint(px, size, &part, things, text)
        }
        self.spent.1 += from.elapsed().as_secs_f64() * 1e3;
        s.own.attach(Some(&b.own), 0, 0);
        damage.iter().for_each(|r| s.own.damage_buffer(r.x, r.y, r.w, r.h));
        s.view.set_destination(s.size.0, s.size.1);
        s.own.frame(&self.qh, id);
        s.own.commit();
        b.busy = true;
        s.waiting = Some(Instant::now());
        s.sent += 1;
        true
    }
    /// `count` pictures of this surface have their memory before they are needed, and room to grow up to the whole screen.
    pub fn ready(&mut self, id: Id, count: usize) {
        let Some(s) = self.surfaces.get_mut(&id).filter(|s| s.ready && s.size.0 > 0) else { return };
        let size = dots(s.size, s.scale);
        while s.buffers.len() < count {
            match buffer(&self.shm, &self.qh, id, size, s.most) {
                Ok(b) => s.buffers.push(b),
                Err(_) => return,
            }
        }
    }
    /// When a picture that had to wait is due, even if the screen says nothing (a surface that is covered).
    pub fn due(&self) -> Option<Instant> {
        self.surfaces.values().filter(|s| s.late).filter_map(|s| s.waiting).min().map(|t| t + Duration::from_millis(40))
    }
    pub fn wake(&mut self) {
        for s in self.surfaces.values_mut() {
            if s.late && s.waiting.is_some_and(|t| t.elapsed() >= Duration::from_millis(40)) {
                (s.waiting, s.sent, s.late) = (None, 0, false);
                self.events.push(Event::Draw)
            }
        }
    }

    pub fn point(&mut self, cursor: Cursor) {
        if self.cursor != Some(cursor) {
            if let Some((_, Some(d))) = &self.pointer {
                d.set_shape(self.entered, cursor);
                self.cursor = Some(cursor)
            }
        }
    }
    /// The keyboard goes back to the windows as soon as something else than these surfaces is clicked.
    pub fn hold(&mut self, ids: &[Id]) {
        if self.grab.as_ref().map_or(&[][..], |g| &g.1) == ids {
            return;
        }
        if let Some((g, _)) = self.grab.take() {
            g.destroy()
        }
        let Some(m) = self.grabs.as_ref().filter(|_| !ids.is_empty()) else { return };
        let g = m.create_grab(&self.qh, ());
        ids.iter().filter_map(|i| self.surfaces.get(i)).for_each(|s| g.add_surface(&s.own));
        g.commit();
        self.grab = Some((g, ids.to_vec()))
    }

    // ---- Keys -------------------------------------------------------------------------------
    pub fn repeat_due(&self) -> Option<Instant> {
        self.held.map(|h| h.1)
    }
    pub fn repeat(&mut self) {
        if let Some((key, at)) = self.held.filter(|h| h.1 <= Instant::now()) {
            self.held = Some((key, at.max(Instant::now() - Duration::from_millis(100)) + Duration::from_millis(self.pace.1 as u64)));
            self.press(key, false)
        }
    }
    fn press(&mut self, key: xkb::Keycode, first: bool) {
        use xkb::compose::Status;
        let Some(t) = &mut self.typing else { return };
        let on = |n: &str| t.state.mod_name_is_active(n, xkb::STATE_MODS_EFFECTIVE);
        let mods = Mods { ctrl: on(xkb::MOD_NAME_CTRL), shift: on(xkb::MOD_NAME_SHIFT), alt: on(xkb::MOD_NAME_ALT), logo: on(xkb::MOD_NAME_LOGO) };
        let mut sym = t.state.key_get_one_sym(key);
        let mut text = t.state.key_get_utf8(key);
        if let Some(c) = &mut t.compose {
            if first {
                c.feed(sym);
            }
            match c.status() {
                // (accents: the letter comes with the next key)
                Status::Composing => return,
                Status::Composed if first => {
                    text = c.utf8().unwrap_or_default();
                    sym = c.keysym().unwrap_or(sym);
                    c.reset()
                }
                Status::Cancelled => {
                    c.reset();
                    return;
                }
                _ => {}
            }
        }
        if mods.ctrl || mods.alt || mods.logo || text.chars().any(char::is_control) {
            text.clear()
        }
        self.events.push(Event::Key { sym, text, mods })
    }
}
fn dots(size: (i32, i32), scale: f64) -> (i32, i32) {
    ((size.0 as f64 * scale).round() as i32, (size.1 as f64 * scale).round() as i32)
}
fn buffer(shm: &wl_shm::WlShm, qh: &QueueHandle<Inner>, id: Id, size: (i32, i32), most: usize) -> std::io::Result<Buffer> {
    use rustix::{fs, mm};
    let len = (size.0 * size.1 * 4) as usize;
    let room = most.max(len);
    let file = fs::memfd_create("vanta", fs::MemfdFlags::CLOEXEC)?;
    fs::ftruncate(&file, room as u64)?;
    let map: *mut u32 = unsafe { mm::mmap(std::ptr::null_mut(), room, mm::ProtFlags::READ | mm::ProtFlags::WRITE, mm::MapFlags::SHARED, &file, 0)? }.cast();
    // Memory takes milliseconds to come: what is needed now is there at once, the rest only when it is used.
    let _ = unsafe { mm::madvise(map.cast(), len, mm::Advice::LinuxPopulateWrite) };
    let pool = shm.create_pool(file.as_fd(), room as i32, qh, ());
    let own = pool.create_buffer(0, size.0, size.1, size.0 * 4, wl_shm::Format::Argb8888, qh, id);
    Ok(Buffer { own, pool, map, room, used: len, len, size, busy: false, shown: Shown::default() })
}

delegate_noop!(Inner: wl_compositor::WlCompositor);
delegate_noop!(Inner: wl_region::WlRegion);
delegate_noop!(Inner: wl_shm_pool::WlShmPool);
delegate_noop!(Inner: ignore wl_shm::WlShm);
delegate_noop!(Inner: layer_shell::ZwlrLayerShellV1);
delegate_noop!(Inner: wp_viewporter::WpViewporter);
delegate_noop!(Inner: wp_viewport::WpViewport);
delegate_noop!(Inner: scale_manager::WpFractionalScaleManagerV1);
delegate_noop!(Inner: output_manager::ZxdgOutputManagerV1);
delegate_noop!(Inner: shape_manager::WpCursorShapeManagerV1);
delegate_noop!(Inner: shape_device::WpCursorShapeDeviceV1);
delegate_noop!(Inner: shortcut_manager::HyprlandGlobalShortcutsManagerV1);
delegate_noop!(Inner: grab_manager::HyprlandFocusGrabManagerV1);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Inner {
    fn event(s: &mut Self, registry: &wl_registry::WlRegistry, e: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_registry::Event::Global { name, interface, version } if interface == "wl_output" => s.add_output(registry, name, version),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(n) = s.outputs.iter().position(|o| o.global == name) {
                    let o = s.outputs.remove(n);
                    if let Some(l) = o.logical {
                        l.destroy()
                    }
                    if o.own.version() >= 3 {
                        o.own.release()
                    }
                    s.events.push(Event::Screens)
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_output::WlOutput, u32> for Inner {
    fn event(s: &mut Self, _: &wl_output::WlOutput, e: wl_output::Event, global: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some(o) = s.outputs.iter_mut().find(|o| o.global == *global) else { return };
        match e {
            wl_output::Event::Geometry { physical_width, .. } => o.screen.wide.0 = physical_width as f64,
            wl_output::Event::Mode { flags: WEnum::Value(f), width, .. } if f.contains(wl_output::Mode::Current) => o.screen.wide.1 = width as f64,
            wl_output::Event::Name { name } => o.screen.name = name,
            wl_output::Event::Done => s.events.push(Event::Screens),
            _ => {}
        }
    }
}
impl Dispatch<output_one::ZxdgOutputV1, u32> for Inner {
    fn event(s: &mut Self, _: &output_one::ZxdgOutputV1, e: output_one::Event, global: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some(o) = s.outputs.iter_mut().find(|o| o.global == *global) else { return };
        match e {
            output_one::Event::LogicalPosition { x, y } => (o.screen.x, o.screen.y) = (x as f64, y as f64),
            output_one::Event::LogicalSize { width, height } => (o.screen.w, o.screen.h) = (width as f64, height as f64),
            _ => {}
        }
        s.events.push(Event::Screens)
    }
}
impl Dispatch<wl_surface::WlSurface, Id> for Inner {
    fn event(_: &mut Self, _: &wl_surface::WlSurface, _: wl_surface::Event, _: &Id, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<layer_one::ZwlrLayerSurfaceV1, Id> for Inner {
    fn event(s: &mut Self, own: &layer_one::ZwlrLayerSurfaceV1, e: layer_one::Event, id: &Id, _: &Connection, _: &QueueHandle<Self>) {
        // (one that was removed and made again has the same name)
        let Some(one) = s.surfaces.get_mut(id).filter(|o| o.layer == *own) else { return };
        match e {
            layer_one::Event::Configure { serial, width, height } => {
                own.ack_configure(serial);
                // An answer to an older size is no news: the size that was asked for last is the one.
                let size = (if one.spec.w > 0 { one.spec.w } else { width as i32 }, if one.spec.h > 0 { one.spec.h } else { height as i32 });
                if !one.ready || one.size != size {
                    (one.ready, one.size) = (true, size);
                    s.events.push(Event::Draw)
                } else {
                    one.own.commit()
                }
            }
            layer_one::Event::Closed => {
                s.surfaces.remove(id);
                s.events.push(Event::Screens)
            }
            _ => {}
        }
    }
}
impl Dispatch<scale_one::WpFractionalScaleV1, Id> for Inner {
    fn event(s: &mut Self, own: &scale_one::WpFractionalScaleV1, e: scale_one::Event, id: &Id, _: &Connection, _: &QueueHandle<Self>) {
        let scale_one::Event::PreferredScale { scale } = e else { return };
        let Some(one) = s.surfaces.get_mut(id).filter(|o| o.fraction.as_ref() == Some(own)) else { return };
        let scale = scale as f64 / 120.0;
        if one.scale != scale {
            one.scale = scale;
            s.events.push(Event::Draw)
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, Id> for Inner {
    fn event(s: &mut Self, own: &wl_buffer::WlBuffer, _: wl_buffer::Event, id: &Id, _: &Connection, _: &QueueHandle<Self>) {
        let Some(one) = s.surfaces.get_mut(id) else { return };
        if let Some(b) = one.buffers.iter_mut().find(|b| b.own == *own) {
            b.busy = false;
            if one.late && one.waiting.is_none() {
                one.late = false;
                s.events.push(Event::Draw)
            }
        }
    }
}
impl Dispatch<wl_callback::WlCallback, Id> for Inner {
    fn event(s: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, id: &Id, _: &Connection, _: &QueueHandle<Self>) {
        let Some(one) = s.surfaces.get_mut(id) else { return };
        (one.waiting, one.sent) = (None, 0);
        if std::mem::take(&mut one.late) {
            s.events.push(Event::Draw)
        }
    }
}
impl Dispatch<shortcut_one::HyprlandGlobalShortcutV1, String> for Inner {
    fn event(s: &mut Self, _: &shortcut_one::HyprlandGlobalShortcutV1, e: shortcut_one::Event, name: &String, _: &Connection, _: &QueueHandle<Self>) {
        s.events.push(Event::Shortcut { name: name.clone(), down: matches!(e, shortcut_one::Event::Pressed { .. }) })
    }
}
impl Dispatch<grab_one::HyprlandFocusGrabV1, ()> for Inner {
    fn event(s: &mut Self, own: &grab_one::HyprlandFocusGrabV1, _: grab_one::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if s.grab.as_ref().is_some_and(|g| g.0 == *own) {
            own.destroy();
            s.grab = None;
            s.events.push(Event::Cleared)
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for Inner {
    fn event(s: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(can) } = e else { return };
        match (can.contains(wl_seat::Capability::Pointer), s.pointer.is_some()) {
            (true, false) => {
                let p = seat.get_pointer(qh, ());
                let d = s.shapes.as_ref().map(|m| m.get_pointer(&p, qh, ()));
                s.pointer = Some((p, d))
            }
            (false, true) => {
                let (p, d) = s.pointer.take().unwrap();
                if let Some(d) = d {
                    d.destroy()
                }
                p.release();
                if let Some(on) = s.over.take() {
                    s.events.push(Event::Leave(on))
                }
            }
            _ => {}
        }
        match (can.contains(wl_seat::Capability::Keyboard), s.keyboard.is_some()) {
            (true, false) => s.keyboard = Some(seat.get_keyboard(qh, ())),
            (false, true) => {
                s.keyboard.take().unwrap().release();
                s.held = None
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Inner {
    fn event(s: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_pointer::{Axis, ButtonState, Event as P};
        match e {
            P::Enter { serial, surface, surface_x, surface_y } => {
                (s.entered, s.cursor, s.at) = (serial, None, (surface_x, surface_y));
                s.over = surface.data::<Id>().copied();
                if let Some(on) = s.over {
                    s.events.push(Event::Move { on, x: surface_x, y: surface_y })
                }
            }
            P::Leave { .. } => {
                if let Some(on) = s.over.take() {
                    s.events.push(Event::Leave(on))
                }
            }
            P::Motion { surface_x, surface_y, .. } => {
                s.at = (surface_x, surface_y);
                let Some(on) = s.over else { return };
                // Only the last place counts when several come together.
                match s.events.last_mut() {
                    Some(Event::Move { on: last, x, y }) if *last == on => (*x, *y) = s.at,
                    _ => s.events.push(Event::Move { on, x: surface_x, y: surface_y }),
                }
            }
            P::Button { button, state, .. } => {
                let button = match button { 0x110 => 1, 0x111 => 3, 0x112 => 2, _ => return };
                if let Some(on) = s.over {
                    s.events.push(Event::Button { on, button, down: state == WEnum::Value(ButtonState::Pressed), x: s.at.0, y: s.at.1 })
                }
            }
            P::Axis { axis: WEnum::Value(Axis::VerticalScroll), value, .. } => s.wheel += value,
            P::AxisValue120 { axis: WEnum::Value(Axis::VerticalScroll), value120 } => s.notches += value120,
            P::Frame => {
                let (by, notches) = (std::mem::take(&mut s.wheel), std::mem::take(&mut s.notches));
                if let Some(on) = s.over.filter(|_| by != 0.0 || notches != 0) {
                    s.events.push(Event::Wheel { on, up: by < 0.0 || notches < 0, by })
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Inner {
    fn event(s: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_keyboard::{Event as K, KeyState};
        match e {
            K::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, size } => s.typing = s.maps.typing(fd, size as usize),
            K::Leave { .. } => {
                s.held = None
            }
            K::Key { key, state: WEnum::Value(state), .. } => {
                let key = xkb::Keycode::new(key + 8);
                if state == KeyState::Released {
                    if s.held.is_some_and(|h| h.0 == key) {
                        s.held = None
                    }
                    return;
                }
                let again = s.pace.1 > 0 && s.typing.as_ref().is_some_and(|t| t.state.get_keymap().key_repeats(key));
                s.held = again.then(|| (key, Instant::now() + Duration::from_millis(s.pace.0 as u64)));
                s.press(key, true)
            }
            K::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(t) = &mut s.typing {
                    t.state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
            }
            K::RepeatInfo { rate, delay } => s.pace = (delay.max(0) as u32, if rate > 0 { 1000 / rate as u32 } else { 0 }),
            _ => {}
        }
    }
}
/// Reading a keyboard takes ten milliseconds: each one is read once, and so is the list of the letters made of several keys.
#[derive(Default)]
struct Maps {
    known: Vec<(Vec<u8>, xkb::Keymap)>,
    made: Option<Option<xkb::compose::Table>>,
}
impl Maps {
    fn typing(&mut self, fd: OwnedFd, size: usize) -> Option<Typing> {
        let mut text = vec![0; size];
        std::fs::File::from(fd).read_exact_at(&mut text, 0).ok()?;
        text.truncate(text.iter().position(|b| *b == 0).unwrap_or(size));
        let made = self.made.get_or_insert_with(|| {
            let place = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|n| crate::env(n)).unwrap_or_else(|| "C".into());
            xkb::compose::Table::new_from_locale(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), std::ffi::OsStr::new(&place), xkb::compose::COMPILE_NO_FLAGS).ok()
        });
        let map = match self.known.iter().position(|k| k.0 == text) {
            Some(n) => self.known[n].1.clone(),
            None => {
                let map = xkb::Keymap::new_from_string(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), String::from_utf8(text.clone()).ok()?, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
                if self.known.len() > 3 { self.known.remove(0); }
                self.known.push((text, map.clone()));
                map
            }
        };
        Some(Typing { state: xkb::State::new(&map), compose: made.as_ref().map(|t| xkb::compose::State::new(t, xkb::compose::STATE_NO_FLAGS)) })
    }
}
/// The whole surface but this part.
pub fn around(w: i32, h: i32, hole: Rect) -> Vec<Rect> {
    let hole = hole.cut(&rect(0, 0, w, h));
    if hole.empty() {
        return vec![rect(0, 0, w, h)];
    }
    [rect(0, 0, w, hole.y), rect(0, hole.y, hole.x, hole.h), rect(hole.right(), hole.y, w - hole.right(), hole.h), rect(0, hole.bottom(), w, h - hole.bottom())].into_iter().filter(|r| !r.empty()).collect()
}
