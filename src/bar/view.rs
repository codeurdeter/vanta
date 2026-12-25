//! The bar itself: where everything is in it, and how it looks.
use super::bar::*;
use crate::screen::draw::*;
use super::find::{self, Pick, Player, Stream};
use super::logic::{self, Item, Lay, Side};
use super::session::Entry;
use crate::screen::text::Kind;
pub use super::ui::Do;
use super::ui::*;
use crate::screen::wl::Cursor;
use serde_json::json;
use std::collections::HashMap;
use std::rc::Rc;

/// The page of the bar that is shown, in points from the top of the bar: `y` and `h` all of it, from and to what the list lets see
/// of it, edge where it is pulled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub key: String,
    pub address: String,
    pub edge: f64,
    pub y: f64,
    pub h: f64,
    pub from: f64,
    pub to: f64,
}
/// Choices beside the bar.
pub struct Menu {
    /// In points, from the top.
    pub y: f64,
    pub lines: Vec<(String, Do)>,
}
/// The first line: the time, then what goes on.
#[derive(Clone, Debug, Default)]
pub struct Foot {
    pub cell: i32,
    pub tall: i32,
    /// Light and sound are lines on it when there is room for them beside all the rest, one button otherwise.
    pub levels: bool,
    pub wide: bool,
    /// The time has a line of its own.
    pub tight: bool,
    pub date: i32,
    pub charge: i32,
}
/// Where everything is, in whole pixels of the screen from the corner of the bar, except where it says points.
#[derive(Default)]
pub struct Geo {
    pub scale: f64,
    /// Between two blocks.
    pub gap: i32,
    /// Points: the width of the bar, of what the bar takes when it fills the screen, of a page shown in it.
    pub narrow: f64,
    pub wide: f64,
    pub low_wide: f64,
    pub broad: bool,
    pub row: i32,
    pub size: (i32, i32),
    /// Without the line on its right.
    pub inner: i32,
    pub foot: Foot,
    pub top: Rect,
    pub tools: Rect,
    pub field: Rect,
    pub spaces: Rect,
    pub body: Rect,
    pub list: Rect,
    pub list_lay: Lay,
    pub notes: Vec<(u32, Rect, bool)>,
    pub notes_head: Rect,
    pub undo: Rect,
    pub put_here: Rect,
    pub bottom: i32,
    pub glue: Rect,
    pub glue_lay: Lay,
    pub spots: Vec<Spot>,
    /// Points: how high each page of the bar would be if it were shown.
    pub low_plan: HashMap<String, f64>,
    pub sheet: Rect,
    /// The most a panel may take.
    pub sheet_most: i32,
    pub levels: Rect,
}
/// Points: how high a row of Alt+Tab is.
pub const WALK_ROW: f64 = 38.0;
pub const FIELD: Field<'static> = Field { sign: "search", hint: "", hint_color: DIM, ground: BLOCK, size: 14.0, left: 35.0, kind: Kind::Plain, align: Align::Left, secret: false, wrap: true };

/// What the controls of a row show: buttons, volume, and a line with the time when what it plays has an end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parts {
    pub buttons: bool,
    pub strip: bool,
    pub time: bool,
}

/// Where tool `i` of the `n` of a wide bar begins: they hold on to its right.
fn tool_at(g: &Geo, n: i32, i: i32) -> i32 {
    let one = 42.0 * g.scale + g.gap as f64;
    (g.wide * g.scale - one * (n - i) as f64).round() as i32
}
impl Bar {
    // ---- What is shown ---------------------------------------------------------------------
    pub fn clock_text(&self) -> String {
        logic::write_date(&self.format, &self.moment)
    }
    pub fn active_row(&self) -> String {
        if self.draft.is_some() {
            return DRAFT.into();
        }
        self.items.iter().find(|i| i.active && i.low == 0.0).map_or(String::new(), |i| i.key.clone())
    }
    /// From 440 on, what a row unfolds takes fewer lines.
    pub fn flat(&self, i: &Item) -> bool {
        let g = &self.geo;
        let many = if i.low > 0.0 { self.items.iter().filter(|i| i.low > 0.0).count() } else { self.listed().len() };
        (if g.broad && many > 1 { g.low_wide / 2.0 } else { g.low_wide }) >= 439.5
    }
    pub fn deck_parts(&self, i: &Item) -> Option<Parts> {
        if !i.deck || !self.personal || !self.expanded {
            return None;
        }
        let h = self.heard.get(&i.key);
        let (s, p) = (i.sound.as_ref(), h.and_then(|h| h.player.as_ref()));
        let inside = s.is_some_and(|s| s.playing.is_some());
        let strip = s.is_some() || p.is_some_and(|p| !i.tab() && p.volume.is_some() && p.control) || h.is_some_and(|h| !h.nodes.is_empty());
        let time = if inside { s.is_some_and(|s| s.duration > 0.0) } else { p.is_some_and(|p| p.length > 0.0) };
        (inside || p.is_some() || strip).then_some(Parts { buttons: inside || p.is_some(), strip, time })
    }
    fn deck_tall(&self, i: &Item) -> f64 {
        self.deck_parts(i).map_or(0.0, |p| self.geo.row as f64 * if p.time && !self.flat(i) { 2.0 } else { 1.0 })
    }
    fn options_tall(&self, i: &Item) -> f64 {
        if self.options != i.key { return 0.0 }
        self.geo.row as f64 * (if self.flat(i) { 3.0 } else { 5.0 } + !self.other_spaces(i).is_empty() as i32 as f64)
    }
    fn unfolds(&self, i: &Item) -> f64 {
        self.options_tall(i) + self.deck_tall(i)
    }
    /// The icons of the programs without a window, only as many as there is room for.
    pub fn shown_tray(&self) -> Vec<Entry> {
        if !self.personal {
            return Vec::new();
        }
        let own = |e: &&Entry| !e.quiet && !e.name.to_lowercase().contains("chrom") && !self.windows.iter().any(|w| logic_same(&w.class, &e.name));
        let old = self.old_tray.iter().filter(|o| !o.1.is_empty()).map(|(id, icon)| Entry { key: format!("x{id}"), icon: icon.clone(), old: Some(*id), ..Entry::default() });
        let most = (((self.geo.narrow - 300.0) / 37.0).floor() as i64).max(2) as usize;
        self.entries.iter().filter(own).cloned().chain(old).take(most).collect()
    }
    pub fn scroll_to(&mut self, y: f64) {
        self.scroll = y.min(self.geo.list_lay.height - self.geo.list.h as f64).max(0.0).round()
    }
    pub fn reveal(&mut self, key: &str) {
        let Some(r) = self.geo.list_lay.rows.get(key) else { return };
        let (from, to, tall) = (r.y, r.y + self.geo.row as f64 + r.extra, self.geo.list.h as f64);
        if to > self.scroll + tall {
            self.scroll_to(to - tall)
        }
        if from < self.scroll {
            self.scroll_to(from)
        }
    }

    // ---- Where it is ------------------------------------------------------------------------
    pub fn measure(&mut self) {
        let id = ("vanta", 0);
        let screen = self.wl.inner.screens().first().cloned().unwrap_or_default();
        let known = self.wl.inner.size(id);
        let mut g = std::mem::take(&mut self.geo);
        g.scale = known.map_or(if g.scale > 0.0 { g.scale } else { 1.0 }, |k| k.1);
        let px = |v: f64| (v * g.scale).round() as i32;
        // Between two blocks: one pixel, two only from a zoom of 200 % or on a very dense screen, and so on.
        let dense = if screen.wide.0 > 0.0 { screen.wide.1 / screen.wide.0 } else { 6.0 };
        g.gap = ((0.16 * dense).round() as i32).min(4).min((g.scale + 0.01).floor() as i32).max(1);
        g.row = px(32.0);
        g.narrow = if self.expanded { self.width.max(self.low_need()).min(self.bar_most()) } else { 32.0 };
        g.wide = if self.filled { self.screen_wide() } else { g.narrow };
        g.low_wide = g.wide - g.gap as f64 / g.scale;
        g.broad = self.expanded && g.wide >= (screen.w / 4.0).max(440.0);
        g.size = (px(g.wide), known.map_or(px(screen.h), |k| k.0.1));
        g.inner = (g.wide * g.scale - g.gap as f64 + 0.01).floor() as i32;
        self.geo = g;
        self.tray = self.shown_tray();
        let mut g = std::mem::take(&mut self.geo);
        let s = g.scale;
        let px = |v: f64| (v * s).round() as i32;
        let (gap, wide, high) = (g.gap, g.inner, g.size.1);
        let mut text = self.text.borrow_mut();
        let mut c = Canvas { things: Vec::new(), clip: rect(0, 0, 0, 0), text: &mut text, scale: g.scale, reach: (-1, -1) };
        // The first line.
        let mut f = Foot { cell: px(if !self.expanded { 28.0 } else if g.wide < 320.0 { 30.0 } else { 38.0 }), tall: px(if self.expanded { 36.0 } else { 28.0 }), ..Foot::default() };
        f.levels = self.expanded && self.personal && (self.light.is_some() || self.sounds.sink().is_some());
        f.charge = if !self.battery.there { 0 } else if !self.expanded { f.cell } else {
            let number = c.width(&self.battery.charge().to_string(), 12.0, Kind::Digits);
            let own = match self.battery.state(self.battery.charging) { "held" => px(20.0), "charging" => px(25.0) + number, _ => px(26.0) + number };
            f.cell.max(own + px(16.0))
        };
        if self.expanded {
            let step = px(8.0);
            f.date = (c.width(&self.clock_text(), 14.0, Kind::Digits) + px(28.0) + step - 1) / step * step;
            let rest = self.tray.len() as i32 * (f.cell + gap) + f.charge + f.cell * 3 + px(20.0);
            f.wide = f.levels && wide - rest - f.date >= px(250.0);
            f.tight = wide - rest - f.date < if f.levels { f.cell } else { 0 }
        }
        let first = if f.tight { px(36.0) + gap } else { 0 };
        g.top = rect(0, 0, wide, if self.expanded { first + f.tall } else { f.tall + self.folded_signs().iter().map(|s| gap + if *s == "battery" { px(34.0) } else { f.tall }).sum::<i32>() });
        // Something new, this page, and where to go.
        let count = if self.personal { 5 } else { 4 };
        let y = g.top.bottom() + gap;
        let line = px(36.0);
        g.field = Rect::default();
        if !self.expanded {
            g.tools = rect(0, y, wide, (count + 1) * line + count * gap)
        } else {
            let n = count + self.filled as i32;
            let own = if g.broad { wide - tool_at(&g, n, 0) } else { wide };
            g.tools = rect(wide - own, y, own, line);
            let room = if g.broad { wide - own - gap } else { wide };
            let mut tall = line;
            if self.editing && self.naming.is_none() {
                let leave = if self.pages.active.is_some_and(|a| a == "address") { px(40.0) } else { 0 };
                let e = self.pages.text("address");
                let style = c.style(FIELD.size, FIELD.kind);
                let own = field_tall(c.text, e, style, room - leave - px(FIELD.left) - px(8.0));
                tall = (own + px(16.0)).max(line).min(px(120.0))
            }
            g.field = rect(0, if g.broad { y } else { y + line + gap }, room, tall)
        }
        let mut y = g.tools.bottom().max(g.field.bottom());
        g.spaces = rect(0, y, wide, if self.spaces.len() > 1 && !self.choosing() { px(28.0) } else { 0 });
        y += g.spaces.h + gap;
        g.body = rect(0, y, wide, (high - y).max(0));
        // What is at the bottom: notifications, a page that was closed, then the stack.
        let shown: Vec<_> = if !self.expanded || self.page == "notes" { Vec::new() } else if self.page.is_empty() { self.notes.iter().rev().take(3).collect() } else { self.notes.iter().rev().filter(|n| self.fresh.contains(&n.id)).take(3).collect() };
        let talls: Vec<(u32, i32, bool)> = shown.iter().map(|n| { let small = !self.fresh.contains(&n.id); (n.id, if small { px(28.0) } else { note_tall(&mut c, n, wide, 3) }, small) }).collect();
        drop(text);
        let head = if !talls.is_empty() && self.page.is_empty() { px(24.0) } else { 0 };
        let zone = talls.iter().map(|t| t.1 + gap).sum::<i32>() + if head > 0 { head + gap } else { 0 };
        let undo = if self.expanded && !self.closed.is_empty() { px(28.0) } else { 0 };
        let put = if self.drag.as_ref().is_some_and(|d| d.low == 0.0) { px(if self.expanded { 48.0 } else { 32.0 }) } else { 0 };
        let others = zone + if undo > 0 { undo + gap } else { 0 } + gap * 4;
        g.sheet_most = px(high as f64 / g.scale * 0.8).min(high - g.top.bottom() - gap - others).max(0);
        // The room is shared: nothing is ever drawn over something else.
        self.geo = g;
        let (row, body) = (self.geo.row as f64, self.geo.body);
        let listed = self.listed();
        let glued = self.glued();
        let list_lay = logic::lines(&listed, self.geo.broad, wide as f64, row, &|i| self.unfolds(i));
        let top = px2(self.geo.scale, 5.0);
        let stack = |extra: &dyn Fn(&Item) -> f64, tall: f64| logic::stack(&glued, self.geo.broad, wide as f64, row, extra, tall, top);
        let titles = if glued.is_empty() { 0.0 } else { stack(&|i| self.deck_tall(i), 0.0).height };
        let (scale, room) = (self.geo.scale, (body.h - others) as f64 - titles);
        // Each one as if it were the one shown: it waits at the size it will have, and nothing moves in it when it comes.
        let mut plan: HashMap<String, f64> = HashMap::new();
        for i in &glued {
            let (want, least, firm) = self.low_own(i, body.h as f64 / scale);
            if want > 0.0 {
                plan.insert(i.key.clone(), logic::height(want * scale, least * scale, firm, room, list_lay.count, row, self.geo.broad).round().max(0.0));
            }
        }
        let front = self.low_front();
        let own = front.as_ref().and_then(|f| plan.get(&f.key)).copied().unwrap_or(0.0);
        // The page closes for a panel or for the choices when these need the room; the titles stay.
        let all = if glued.is_empty() { 0.0 } else { stack(&|i| self.unfolds(i), 0.0).height } + own;
        let free = (body.bottom() - (self.geo.top.bottom() + gap) - others) as f64;
        let fits = if self.choosing() { (body.h - others) as f64 - all > px2(scale, 240.0) } else { self.page.is_empty() || self.pages.tall as f64 <= free - all - 2.0 * gap as f64 };
        let glue_lay = if glued.is_empty() { Lay::default() } else { stack(&|i| self.unfolds(i), if fits { own } else { 0.0 }) };
        let glue = (glue_lay.height.round() as i32).min(body.h - others).max(0);
        drop((listed, glued));
        let g = &mut self.geo;
        (g.list_lay, g.glue_lay) = (list_lay, glue_lay);
        g.low_plan = plan.into_iter().map(|(k, h)| (k, h / scale)).collect();
        g.glue = rect(0, body.bottom() - glue, wide, glue);
        let mut y = g.glue.y - if glue > 0 { gap } else { 0 };
        let mut above = |h: i32| if h > 0 { y -= h; let r = rect(0, y, wide, h); y -= gap; r } else { rect(0, y, wide, 0) };
        g.put_here = above(put);
        g.undo = above(undo);
        g.notes = talls.iter().rev().map(|(id, h, small)| (*id, above(*h), *small)).collect();
        g.notes_head = above(head);
        g.bottom = if y + gap >= body.bottom() { body.bottom() - gap } else { y };
        g.list = rect(0, body.y, wide, (g.bottom - body.y).max(0));
        // (nothing at the bottom: only the line under the list)
        g.spots = match front.filter(|_| glue > 0 && g.glue_lay.tall > 0.0) {
            None => Vec::new(),
            Some(f) => {
                self.glue_scroll = self.glue_scroll.min(g.glue_lay.height - glue as f64).max(0.0);
                let edge = g.glue.y as f64 - self.glue_scroll;
                let at = edge + g.glue_lay.page - gap as f64;
                let p = |v: f64| v / scale;
                vec![Spot { key: f.key, address: f.address, edge: p(edge), y: p(at), h: p(g.glue_lay.tall), from: p(at.max(g.glue.y as f64)), to: p((at + g.glue_lay.tall).min(g.glue.bottom() as f64)) }]
            }
        };
        g.sheet = rect(0, g.top.bottom() + gap, wide, if self.page.is_empty() || !self.expanded { 0 } else { self.pages.tall.min(g.sheet_most) });
        let (w, one) = (wide, px(36.0));
        let n = self.light.is_some() as i32 + self.sounds.sink().is_some() as i32;
        g.levels = rect(0, g.top.bottom() + gap, w, if g.wide < 260.0 { n * one + (n - 1) * gap } else { one });
        g.foot = f;
        self.scroll_to(self.scroll)
    }
    /// Under the time, from the top.
    fn folded_signs(&self) -> Vec<&'static str> {
        let mut all = vec!["tray"; self.tray.len()];
        if self.battery.there { all.push("battery") }
        if self.personal { all.push("notes") }
        all.extend(["night", "settings", "unfold"]);
        all
    }

    // ---- How it looks -------------------------------------------------------------------------
    pub fn draw_bar(&self, u: &mut Ui) -> i32 {
        let g = &self.geo;
        let (w, h) = g.size;
        // What it paints behind everything: all of it but the hole where a page of the bar lies.
        let mut y = 0;
        for s in g.spots.iter().filter(|s| s.to - s.from >= 1.0) {
            let (from, to) = (px(g.scale, s.from), px(g.scale, s.to));
            u.c.fill(rect(0, y, w, from - y), grey(GROUND));
            u.c.fill(rect(g.size.0 - g.gap, from, g.gap, to - from), grey(GROUND));
            y = to
        }
        u.c.fill(rect(0, y, w, h - y), grey(GROUND));
        self.draw_first(u);
        self.draw_tools(u);
        if self.expanded {
            self.draw_field(u)
        }
        self.draw_spaces(u);
        let whole = u.c.clip;
        if self.talking() {
            u.c.clip = g.list;
            self.draw_talk(u)
        } else if self.choosing() {
            u.c.clip = g.list;
            self.draw_choices(u)
        } else {
            u.c.clip = g.list;
            self.draw_list(u)
        }
        u.c.clip = whole;
        self.draw_drag(u);
        self.draw_bottom(u);
        u.c.clip = whole;
        self.draw_dragged(u);
        if let Some(edge) = self.stack_line() {
            // The height of the page of the bar: the handle above its stack gives it the room of the list, or gives it back. Double
            // click: its own shape again.
            let r = rect(0, px(g.scale, edge - 5.0), g.inner - px(g.scale, 9.0), px(g.scale, 14.0));
            let name = ("sash", key("stack"));
            if self.lit_lines.iter().any(|l| l == "stack") || self.over.sash && u.over(name) && !u.held(name) {
                let t = px(g.scale, 2.0);
                u.c.fill(rect(r.x, r.y + (r.h - t) / 2, r.w, t), grey(0xd4d4d8))
            }
            u.hit_as(r, name, Act::Pull(Rc::new(|b, p| match p {
                Pull::Down(_, y) => {
                    b.over.start = (0.0, y);
                    b.stack_take()
                }
                Pull::Move(_, y) => b.stack_to((b.over.start.1 - y) / b.geo.scale),
                Pull::Up => b.stack_end(),
                Pull::Twice => {
                    b.stack_end();
                    b.low_size(0.0);
                    b.refresh()
                }
            })), None, if self.over.sash { Cursor::NsResize } else { Cursor::Default })
        }
        // The panel, right under the first line: over the actions and the tabs, which stay where they are.
        let mut tall = 0;
        if self.expanded && !self.page.is_empty() {
            let s = g.sheet;
            let down = rect(0, s.y, w - g.gap, s.h + g.gap);
            u.c.fill(rect(0, down.bottom(), down.w, (g.bottom - down.bottom()).max(0)), faint(GROUND, 0xa0));
            u.c.fill(down, grey(GROUND));
            u.hit_as(down, ("panel", 0), Act::Solid, Some(Rc::new(|_, _, _| {})), Cursor::Default);
            u.c.clip = s;
            tall = self.draw_panel(u, s);
            u.c.clip = whole
        }
        if self.levels_shown() {
            let r = g.levels;
            u.c.fill(r, grey(GROUND));
            u.hit_as(r, ("levels", 0), Act::Solid, Some(Rc::new(|_, _, _| {})), Cursor::Default);
            self.draw_levels(u, r, g.wide < 260.0)
        }
        self.draw_edge(u, rect(w - px(g.scale, 9.0), 0, px(g.scale, 9.0), h), 3.5, g.wide - 9.0);
        tall
    }
    /// The line above the stack of the bar, where it can be pulled.
    pub fn stack_line(&self) -> Option<f64> {
        let g = &self.geo;
        g.spots.first().filter(|s| s.edge * g.scale >= g.glue.y as f64 - 1.0 && self.page.is_empty() && !self.choosing() && self.drag.is_none()).map(|s| s.edge)
    }
    pub fn levels_shown(&self) -> bool {
        let f = &self.geo.foot;
        f.levels && !f.wide && (self.over.near || self.over.kept || !self.flashed.is_empty())
    }
    /// Its edge: taken anywhere on it, it follows the pointer from where it was. `from`: where this part of the handle starts, in points.
    pub fn draw_edge(&self, u: &mut Ui, r: Rect, mark: f64, from: f64) {
        let name = ("sash", key("bar"));
        if self.lit_lines.iter().any(|l| l == "bar") || self.over.sash && u.over(name) && !u.held(name) {
            let t = u.px(2.0);
            u.c.fill(rect(r.x + (r.w - t) / 2 + u.px(mark), r.y, t, r.h), grey(0xd4d4d8))
        }
        let scale = u.c.scale;
        u.hit_as(r, name, Act::Pull(Rc::new(move |b, p| match p {
            Pull::Down(x, _) => {
                b.over.start = (b.geo.wide - from - (x - r.x as f64) / scale, 0.0);
                b.edge_take()
            }
            Pull::Move(x, _) => b.edge_to(from + (x - r.x as f64) / scale + b.over.start.0),
            Pull::Up => b.edge_end(),
            Pull::Twice => {}
        })), None, if self.over.sash || u.held(name) { Cursor::EwResize } else { Cursor::Default })
    }
    fn draw_levels(&self, u: &mut Ui, r: Rect, down: bool) {
        let mut all: Vec<bool> = Vec::new();
        if self.light.is_some() { all.push(true) }
        if self.sounds.sink().is_some() { all.push(false) }
        let spots = if down { let h = u.px(36.0); (0..all.len() as i32).map(|n| rect(r.x, r.y + n * (h + u.gap), r.w, h)).collect() } else { cells(r, u.gap, &vec![Cell::Share(1.0); all.len()]) };
        for (light, r) in all.into_iter().zip(spots) {
            if light {
                // Its sign is the night light.
                let night: Do = Rc::new(|b| b.night_toggle());
                u.gauge(r, ("light", 0), if self.kelvin == 6500 { "sun" } else { "moon" }, self.light.unwrap_or(0) as f64, false, self.flashed == "light", night, Rc::new(|b| b.show("settings")), Rc::new(|b, v, _| if b.light != Some(v as i64) { b.set_light(v) }));
            } else {
                let (v, off) = self.sounds.main().map_or((0.0, false), |m| (m.0 * 100.0, m.1));
                let sign = if off { "volume-x" } else if v < 34.0 { "volume" } else if v < 67.0 { "volume-1" } else { "volume-2" };
                u.gauge(r, ("loud", 0), sign, v, off, self.flashed == "sound", Rc::new(|b| b.sounds.mute_main()), Rc::new(|b| b.show("sound")), Rc::new(|b, v, _| b.sounds.set_main(v / 100.0)));
            }
        }
    }
    /// One surface, only what is under the pointer is a block. In a small bar the time has a line of its own, and the signs share the
    /// next one equally, like the actions.
    fn draw_first(&self, u: &mut Ui) {
        let (g, f) = (&self.geo, &self.geo.foot);
        let gap = g.gap;
        if self.expanded {
            u.c.fill(g.top, grey(BLOCK))
        }
        let time = |u: &mut Ui, r: Rect| {
            let on = self.page == "clock";
            let over = u.over(("clock", 0));
            u.c.fill(r, grey(if on { 0x2b2b33 } else if over { 0x212127 } else { BLOCK }));
            if self.expanded {
                let (m, room) = (u.px(12.0), r.w - u.px(14.0));
                let style = u.c.style(14.0, Kind::Digits);
                let parts = logic::shorter(&self.clock_text(), room as f32, &mut |t| u.c.text.run(t, style).width);
                let mut x = r.x + m;
                // The time stands out from the rest.
                for (t, time) in parts {
                    let w = u.c.width(&t, 14.0, Kind::Digits);
                    u.c.write_as(rect(x, r.y, w.min(r.right() - x), r.h), &t, 14.0, Kind::Digits, grey(if time { WHITE } else if over || on { 0xd4d4da } else { DIM }), Align::Left);
                    x += w
                }
            } else {
                u.c.write_as(r, &logic::write_date("HH:mm", &self.moment), 10.0, Kind::Digits, grey(WHITE), Align::Middle);
            }
            u.hit(r, ("clock", 0), Act::Click(click(|b| b.show("clock"))))
        };
        let mut signs: Vec<(&'static str, usize)> = Vec::new();
        if self.expanded && !f.tight { signs.push(("time", 0)) }
        if !self.expanded { signs.push(("time", 0)) }
        if f.wide { signs.push(("levels", 0)) }
        let own = self.folded_signs();
        let mut t = 0;
        for s in own {
            match s {
                "tray" => { signs.push((s, t)); t += 1 }
                "battery" => {
                    if f.levels && !f.wide { signs.push(("levels-key", 0)) }
                    signs.push((s, 0))
                }
                "night" if self.expanded => {
                    if self.personal { signs.push(("clipboard", 0)) }
                    if !self.personal || self.light.is_none() { signs.push((s, 0)) }
                }
                "unfold" if self.expanded => {}
                s => signs.push((s, 0)),
            }
        }
        if f.levels && !f.wide && !self.battery.there {
            let at = signs.iter().position(|s| s.0 == "notes" || s.0 == "clipboard" || s.0 == "settings").unwrap_or(signs.len());
            signs.insert(at, ("levels-key", 0))
        }
        let badge = if self.expanded && !self.notes.is_empty() { self.notes.len().to_string() } else { String::new() };
        let places: Vec<Rect> = if !self.expanded {
            let mut y = 0;
            signs.iter().map(|s| { let h = if s.0 == "battery" { u.px(34.0) } else { f.tall }; let r = rect(0, y, g.inner, h); y += h + gap; r }).collect()
        } else {
            let y = if f.tight { time(u, rect(0, 0, g.inner, u.px(36.0))); u.px(36.0) + gap } else { 0 };
            let all: Vec<Cell> = signs.iter().map(|s| match s.0 {
                "time" if f.wide => Cell::Own(f.date),
                "time" => Cell::Share(1.0),
                "levels" => Cell::Share(2.0),
                "tray" => Cell::Own(f.cell),
                _ if f.tight => Cell::Share(1.0),
                "battery" => Cell::Own(f.charge),
                "notes" if !badge.is_empty() => Cell::Own(f.cell + u.px(12.0)),
                _ => Cell::Own(f.cell),
            }).collect();
            cells(rect(0, y, g.inner, f.tall), gap, &all)
        };
        let size = if self.expanded { 18.0 } else { 16.0 };
        for ((s, n), r) in signs.into_iter().zip(places) {
            // Each sign opens its panel, right under light and sound, and a line marks the open one.
            let entry = |u: &mut Ui, page: &'static str, sign: &str, badge: &str, idle: u32, on: bool| {
                u.tool(r, ("open", key(page)), Tool { sign, size, badge, idle, on, ..Tool::default() }, click(move |b| b.show(page)));
                if self.expanded && on {
                    let t = u.px(2.0);
                    u.c.fill(rect(r.x, r.bottom() - t, r.w, t), grey(WHITE))
                }
            };
            match s {
                "time" => time(u, r),
                "levels" => self.draw_levels(u, r, false),
                "tray" => {
                    let Some(e) = self.tray.get(n).cloned() else { continue };
                    let name = ("tray", key(&e.key));
                    u.c.fill(r, grey(if u.pressed(name) { 0x3a3a42 } else if u.over(name) { 0x2b2b33 } else { BLOCK }));
                    let side = u.px(18.0);
                    let i = match &e.raw { Some(raw) => self.icons.borrow_mut().raw(&format!("{}{}", e.key, e.mark), raw, side, side), None => self.icons.borrow_mut().get(&self.mail, &e.icon, side, side) };
                    if let Some(i) = i {
                        u.c.image(&i, r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, 255)
                    }
                    let at = ((r.x + r.w / 2) as f64 / g.scale, r.y as f64 / g.scale);
                    u.hit(r, name, Act::Click(Rc::new(move |b, button| b.tray_press(&e, button, at))))
                }
                "levels-key" => {
                    // Under the pointer it unfolds both over the line below; a click keeps them there. The wheel on it is the sound.
                    let t = Tool { sign: if self.sounds.muted() { "volume-x" } else { "sliders-horizontal" }, idle: 0xa5a5ae, on: self.levels_shown(), ..Tool::default() };
                    u.tool(r, ("levels-key", 0), t, click(|b| { b.over.kept = !b.over.kept; b.over.near = b.over.kept }));
                    if let Some(h) = u.hits.last_mut() {
                        h.wheel = Some(Rc::new(|b, up, _| b.nudge_sound(up)))
                    }
                }
                "battery" => self.draw_charge(u, r),
                "notes" => entry(u, "notes", if self.quiet { "bell-off" } else { "bell" }, &badge, if self.notes.is_empty() { 0xa5a5ae } else { WHITE }, self.page == "notes"),
                "clipboard" => entry(u, "clipboard", "clipboard", "", 0xa5a5ae, self.page == "clipboard"),
                "settings" => entry(u, "settings", "settings", "", IDLE, self.page == "settings" || !self.came_from.is_empty() && !self.page.is_empty()),
                "night" => u.tool(r, ("night", 0), Tool { sign: "moon", size, idle: 0xa5a5ae, on: self.kelvin != 6500, ..Tool::default() }, click(|b| b.night_toggle())),
                _ => u.tool(r, ("unfold", 0), Tool { sign: "chevrons-right", size, ..Tool::default() }, click(|b| b.toggle())),
            }
        }
    }
    fn draw_charge(&self, u: &mut Ui, r: Rect) {
        let (name, on) = (("open", key("battery")), self.page == "battery");
        let over = u.over(name);
        let charge = self.battery.charge();
        u.tool(r, name, Tool { on, ..Tool::default() }, click(|b| b.show("battery")));
        let ink = grey(if on || over || self.battery.unplugged && charge <= 15 { WHITE } else { 0xa5a5ae });
        let state = self.battery.state(self.battery.charging);
        let number = if state == "held" { String::new() } else { charge.to_string() };
        let size = if self.expanded { 12.0 } else { 10.0 };
        let (wide, space) = (u.c.width(&number, size, Kind::Digits), u.px(5.0));
        // Plugged in: the battery with its bolt while it fills, the plug alone once held at its limit. Otherwise its level, drawn.
        let drawn = state == "battery";
        let (w, h) = if drawn { (u.px(21.0), u.px(11.0)) } else { let s = u.px(if self.expanded { 20.0 } else { 18.0 }); (s, s) };
        let (x, y) = if self.expanded { (r.x + (r.w - w - if wide > 0 { space + wide } else { 0 }) / 2, r.y + (r.h - h) / 2) } else { (r.x + (r.w - w) / 2, r.y + (r.h - h - if wide > 0 { u.px(13.0) } else { 0 }) / 2) };
        if drawn {
            let (t, p) = (u.px(1.0).max(1), u.px(2.0));
            let body = rect(x, y, u.px(19.0), h);
            u.c.border(body, t, ink);
            u.c.fill(rect(x + u.px(20.0), y + u.px(4.0), t, u.px(3.0)), ink);
            let room = body.w - 2 * p;
            u.c.fill(rect(x + p, y + p, (room as f64 * charge.clamp(0, 100) as f64 / 100.0).round().max(1.0) as i32, h - 2 * p), ink)
        } else {
            u.c.sign(rect(x, y, w, h), if state == "held" { "plug" } else { "battery-charging" }, if self.expanded { 20.0 } else { 18.0 }, ink)
        }
        if self.expanded {
            u.c.write_as(rect(x + w + space, r.y, wide + 2, r.h), &number, size, Kind::Digits, ink, Align::Left);
            if on {
                let t = u.px(2.0);
                u.c.fill(rect(r.x, r.bottom() - t, r.w, t), grey(WHITE))
            }
        } else {
            u.c.write_as(rect(r.x, y + h, r.w, u.px(13.0)), &number, size, Kind::Digits, ink, Align::Middle);
        }
    }
    /// The most used actions: equal cells that never move. Something new, then this page. On the right of "Go to" in a wide bar, above
    /// it otherwise.
    fn draw_tools(&self, u: &mut Ui) {
        let g = &self.geo;
        let page = self.active_tab().is_some();
        let loading = self.loading();
        let mut all: Vec<(&'static str, f64, bool, Click)> = Vec::new();
        if self.personal {
            all.push(("terminal", 18.0, true, click(|b| {
                b.opens("Terminal");
                b.terminal(&[])
            })))
        }
        all.push(("plus", 20.0, true, click(|b| {
            b.new_page()
        })));
        all.push((if loading { "x" } else { "rotate-cw" }, 18.0, page, click(|b| b.reload())));
        all.push(("arrow-left", 18.0, page, click(|b| b.tell_here(json!({"op": "go_back"})))));
        all.push(("arrow-right", 18.0, page, click(|b| b.tell_here(json!({"op": "go_forward"})))));
        if !self.expanded { all.push(("search", 18.0, true, click(|b| b.edit(true)))) }
        // Where the pages went: they come back from there.
        if self.filled && self.expanded { all.push(("chevrons-left", 18.0, true, click(|b| b.unfill()))) }
        let r = g.tools;
        if g.broad {
            u.c.fill(rect(r.x, r.y, r.w, r.h.max(g.field.h)), grey(BLOCK))
        }
        let places: Vec<Rect> = if g.broad {
            let n = all.len() as i32;
            (0..n).map(|i| { let x = tool_at(g, n, i); rect(x, r.y, if i + 1 == n { g.inner } else { tool_at(g, n, i + 1) - g.gap } - x, r.h) }).collect()
        } else if self.expanded { cells(r, g.gap, &vec![Cell::Share(1.0); all.len()]) } else { let h = u.px(36.0); (0..all.len() as i32).map(|n| rect(0, r.y + n * (h + g.gap), g.inner, h)).collect() };
        for (n, ((sign, size, ok, act), r)) in all.into_iter().zip(places).enumerate() {
            u.tool(r, ("tool", n as u64), Tool { sign, size, off: !ok, ..Tool::default() }, act)
        }
    }
    /// Address, and everything that can be opened. While editing, the full address unfolds.
    fn draw_field(&self, u: &mut Ui) {
        let r = self.geo.field;
        let (own, leave) = (u.px(40.0), self.editing && self.pages.active.is_some_and(|a| a == "address" || a == "name"));
        let inner = rect(r.x, r.y, r.w - if leave { own } else { 0 }, r.h);
        if let Some(n) = &self.naming {
            u.field(inner, "name", Field { hint: n.hint, ..Field::default() });
        } else {
            let on = self.editing && self.pages.active == Some("address");
            let tab = self.active_tab();
            let short = tab.map(|t| find::short_url(&t.url)).filter(|t| !t.is_empty());
            let hint = if self.talking() { if self.talk.as_ref().is_some_and(|t| t.busy) { "" } else { "Ask more…" } } else if self.choosing() || on { "App, page, file, question?" } else { short.as_deref().unwrap_or("Go to…") };
            let tall = u.field(inner, "address", Field { hint, hint_color: if tab.is_some() && !self.editing { IDLE } else { DIM }, ..FIELD });
            // What Enter will do, after the typed letters. The right arrow writes it.
            let e = self.pages.text("address");
            if let Some(rest) = self.rest().filter(|_| on && !e.is_empty() && tall < u.px(24.0) && self.pages.fields["address"].at == e.len() && self.pages.fields["address"].from == e.len()) {
                let left = u.px(35.0) + u.c.width(e, 14.0, Kind::Plain) + u.px(1.0);
                u.c.write(rect(inner.x + left, inner.y, inner.w - left - u.px(4.0), inner.h), &rest, 14.0, grey(0x77777f), Align::Left);
            }
        }
        if leave {
            // Always at the same place: one click leaves, whatever was being done.
            let x = rect(r.right() - own, r.y, own, r.h);
            u.c.fill(x, grey(BLOCK));
            u.glyph(x, ("leave", 0), "x", 18.0, IDLE, click(|b| b.end_edit()))
        }
    }
    /// What the first choice adds to the typed letters.
    pub fn rest(&self) -> Option<String> {
        let c = self.choices.get(usize::try_from(self.choice).ok()?).filter(|_| self.choosing() && !self.query.is_empty())?;
        match &c.pick {
            Pick::Web { search: true, .. } | Pick::Sum => None,
            _ if c.key == "web" => None,
            _ if !c.rest.is_empty() => Some(c.rest.clone()),
            Pick::Web { url, .. } => Some(format!(" — {}", if c.value.is_empty() { find::short_url(url) } else { c.value.clone() })),
            _ => Some(format!(" — {}", c.text)),
        }
    }
    /// Only there once a second one exists. A row can be dropped on a name.
    fn draw_spaces(&self, u: &mut Ui) {
        let r = self.geo.spaces;
        if r.h == 0 {
            return;
        }
        let all: Vec<&Space> = self.spaces.iter().filter(|s| self.expanded || s.id == self.space).collect();
        for (s, r) in all.iter().zip(cells(r, u.gap, &vec![Cell::Share(1.0); all.len()])) {
            let (current, over) = (s.id == self.space, self.over_space == s.id);
            let text: String = if self.expanded { s.name.clone() } else { s.name.chars().take(2).collect() };
            let (own, y) = ((*s).clone(), r.y as f64 / self.geo.scale);
            u.line(r, ("space", key(&s.id)), Line { text: &text, middle: true, on: current || over, ..Line::default() }, Rc::new(move |b, button| match button {
                3 => {
                    let (a, c) = (own.clone(), own.id.clone());
                    b.menu = Some(Menu { y, lines: vec![("Rename".into(), Rc::new(move |b: &mut Bar| b.rename_space(&a)) as Do), ("New space".into(), Rc::new(|b: &mut Bar| b.new_space(None))), ("Remove, keep its pages".into(), Rc::new(move |b: &mut Bar| b.remove_space(&c)))] })
                }
                1 if b.expanded => b.go_space(&own.id, false),
                1 => b.next_space(1),
                _ => {}
            }));
            if let Some(h) = u.hits.last_mut() {
                h.wheel = Some(Rc::new(|b, up, _| b.next_space(if up { -1 } else { 1 })))
            }
            if current || over {
                let t = u.px(2.0);
                u.c.fill(rect(r.x, r.bottom() - t, r.w, t), grey(if over { DIM } else { WHITE }))
            }
        }
    }

    // ---- The rows ----------------------------------------------------------------------------
    fn draw_list(&self, u: &mut Ui) {
        let g = &self.geo;
        let (l, all) = (g.list, g.list_lay.height);
        u.hit_as(l, ("list", 0), Act::None, Some(Rc::new(|b, _, by| b.scroll_to(b.scroll + by * b.geo.scale))), Cursor::Default);
        for i in self.listed() {
            if let Some(p) = g.list_lay.rows.get(&i.key) {
                let r = rect(l.x + p.x as i32, l.y + (p.y - self.scroll) as i32, p.w as i32, (g.row as f64 + p.extra) as i32);
                if r.bottom() > l.y && r.y < l.bottom() {
                    self.draw_row(u, i, r, p.cut, p.down)
                }
            }
        }
        // More tabs than room: how far the list is. Between the two columns, where it is also pulled; with one column, against the edge
        // of the bar.
        if self.expanded && all > l.h as f64 + 1.0 {
            let name = ("thumb", 0);
            let h = (l.h as f64 * l.h as f64 / all).round().max(u.px(28.0) as f64) as i32;
            let (way, more) = ((l.h - h) as f64, all - l.h as f64);
            let x = if g.broad { l.w / 2 - g.gap - u.px(6.0) } else { l.w - u.px(9.0) };
            let r = rect(l.x + x, l.y + (way * (self.scroll / more.max(1.0)).min(1.0)).round() as i32, u.px(13.0), h);
            let ink = if u.held(name) { WHITE } else if u.over(name) && g.broad { IDLE } else if u.over(("list", 0)) { DIM } else { 0x4a4a53 };
            let (x, w) = (u.px(if g.broad { 5.0 } else { 6.0 }), u.px(3.0));
            u.c.fill(rect(r.x + x, r.y, w, r.h), grey(ink));
            if g.broad {
                u.hit(r, name, Act::Pull(Rc::new(move |b, p| match p {
                    Pull::Down(_, y) => b.over.start = (0.0, y - r.y as f64),
                    Pull::Move(_, y) => if way > 0.0 { b.scroll_to((y - b.over.start.1 - l.y as f64) / way * more) },
                    _ => {}
                })))
            }
        }
        if self.expanded && self.tabs.is_empty() {
            let text = if self.online { "Chrome is ready, with no window open." } else if self.windows.iter().any(|w| w.chrome()) { "Connecting to Chrome…" } else { "Chrome is stopped. Open starts it again." };
            let m = u.px(8.0);
            u.c.paragraph(rect(l.x + m, l.y + all as i32 + 2 * m, l.w - 2 * m, 1), text, 12.0, Kind::Plain, grey(QUIET), 4);
        }
    }
    /// The icon of a page or of a program; empty for a page that has none, or none yet.
    fn picture(&self, i: &Item) -> String {
        if i.tab() {
            return if embedded(&i.icon) { i.icon.to_string() } else { String::new() }
        }
        super::apps::lookup(&self.apps, &i.app).map(|a| a.icon.clone()).filter(|n| !n.is_empty()).unwrap_or(i.app.clone())
    }
    fn draw_picture(&self, u: &mut Ui, i: &Item, spot: Rect) {
        if !u.icon(spot, &self.picture(i), 16.0, if i.discarded { 102 } else { 255 }) {
            u.c.sign(spot, "globe", 16.0, grey(0x55555e))
        }
    }
    fn draw_row(&self, u: &mut Ui, i: &Item, r: Rect, cut: bool, down: bool) {
        let g = &self.geo;
        let id = key(&i.key);
        let name = ("row", id);
        // A new tab is a row like the others, even if nothing is in it yet.
        let draft = self.draft.as_deref().filter(|_| i.key == DRAFT);
        let vacant = i.gap() && draft.is_none();
        let here = i.gap() && self.blank && self.gap_at == i.key;
        let numbered = self.numbers && i.place < 9 || vacant;
        let merging = self.merge_key == i.key;
        let pictured = !self.expanded;
        let over = u.over(name);
        let block = self.over.view;
        let lit = self.drag.is_none() && (over || block.is_some() && i.block_of() == block);
        let tall = g.row - g.gap;
        let line = rect(r.x, r.y, r.w, tall);
        // Every row is a block of its own, with its controls; pages shown together are one block. An empty place is a hole.
        let body = rect(r.x, r.y, r.w - if cut { g.gap } else { 0 }, r.h - if down { 0 } else { g.gap });
        let from = u.c.things.len();
        let ground = if i.active || here { if lit { 0x32323b } else { 0x2b2b33 } } else if lit { 0x26262d } else if i.shown { 0x1e1e24 } else { ROW };
        if merging { u.c.fill(r, grey(0x33333c)) } else if !vacant || here || lit { u.c.fill(body, grey(ground)) }
        // The row itself: a click opens it, pulled it moves.
        let own = i.clone();
        let other = i.clone();
        u.hit(r, name, Act::Both(Rc::new(move |b, p| b.row_pull(&own, p)), Rc::new(move |b, button| match button {
            2 => b.close(&other),
            3 if !other.gap() && !other.born => b.options = if b.options == other.key { String::new() } else { other.key.clone() },
            _ => {}
        })));
        let (asked, parts) = (self.options == i.key, self.deck_parts(i));
        // Where the page is, when it is not alone on the screen: a small map with its own part lit.
        let sketch = if self.expanded && !vacant { logic::sketch(i, &self.windows) } else { Vec::new() };
        let mut left = u.px(35.0);
        if !sketch.is_empty() {
            let m = rect(r.x + u.px(30.0), r.y, u.px(42.0), tall);
            let map = ("map", id);
            let (dx, dy) = (u.px(7.0), (tall - u.px(18.0)) / 2);
            for p in &sketch {
                let [x, y, w, h] = logic::drawn(p, 28.0, 18.0, 1.0);
                let part = rect(m.x + dx + u.px(x), m.y + dy + u.px(y), u.px(w).max(1), u.px(h).max(1));
                if p.mine && i.hover {
                    u.c.fill(part.inner(-g.gap), grey(ROW))
                }
                u.c.fill(part, grey(if p.bar { 0x5c5c67 } else if !p.mine { 0x41414a } else if u.over(map) || i.shown { WHITE } else { DIM }))
            }
            if !i.born {
                let k = i.key.clone();
                u.hit(m, map, Act::Click(click(move |b| b.options = if b.options == k { String::new() } else { k.clone() })))
            }
            left = m.right() - r.x
        }
        if numbered && (pictured || vacant) {
            let ink = if vacant && !self.numbers && !here && !over { 0x44444c } else { WHITE };
            u.c.write_as(rect(r.x + u.px(10.0), r.y, u.px(16.0), tall), &(i.place + 1).to_string(), 13.0, Kind::Bold, grey(ink), Align::Middle);
        } else {
            let spot = rect(r.x + u.px(10.0), r.y, u.px(16.0), tall);
            if draft.is_some() { u.c.sign(spot, "plus", 16.0, grey(WHITE)) } else { self.draw_picture(u, i, spot) }
        }
        // From the right: the cross, the arrow, the sound. The first two are always there, the sound when there is some.
        let mut right = r.right() - if cut { g.gap } else { 0 };
        if self.expanded {
            let number = self.numbers && !pictured && i.place < 9 && !vacant;
            let mut take = |w: f64| { let w = u.px(w); right -= w; rect(right, r.y, w, tall) };
            if number {
                let spot = take(32.0);
                u.c.write_as(spot, &(i.place + 1).to_string(), 14.0, Kind::Bold, grey(WHITE), Align::Middle);
            } else if !i.locked && (!vacant || over) {
                let (spot, own) = (take(32.0), i.clone());
                u.glyph(spot, ("close", id), "x", 16.0, if over { IDLE } else { 0x55555e }, click(move |b| b.close(&own)))
            }
            // It points where the choices unfold: down in the list, up in the stack of the bar, which grows from the bottom.
            if !i.gap() && !i.born && (asked || !i.locked) {
                let (w, k) = (u.px(30.0), i.key.clone());
                right -= w;
                u.glyph(rect(right, r.y, w, tall), ("more", id), if asked == (i.low > 0.0) { "chevron-down" } else { "chevron-up" }, 16.0, if asked { WHITE } else if over { IDLE } else { 0x55555e }, click(move |b| b.options = if b.options == k { String::new() } else { k.clone() }))
            }
            // One sign of sound at a time: once its controls are open, they have it, and here a quiet line folds them.
            if self.personal && !vacant && (self.heard.contains_key(&i.key) || i.deck) {
                let (w, k) = (u.px(30.0), i.key.clone());
                right -= w;
                let idle = if parts.is_some() { if over { IDLE } else { 0x55555e } } else if over || i.active { 0xb4b4bc } else { QUIET };
                let sign = if parts.is_some() { "minus" } else if i.muted || i.sound.as_ref().is_some_and(|s| s.muted) { "volume-x" } else { "volume-2" };
                u.glyph(rect(right, r.y, w, tall), ("sound", id), sign, 16.0, idle, click(move |b| b.deck(&k)))
            }
            let text = if merging { if vacant { "Put it here" } else if self.drag.as_ref().is_some_and(|d| i.view.is_some() && d.view == i.view) { "Exchange them" } else { "Show together" } } else if vacant { "Empty" } else { draft.map_or(&*i.title, |d| if d.is_empty() { "New tab" } else { d }) };
            let ink = if i.shown || lit || over || merging || here { 0xededf0 } else if vacant { 0x44444c } else if i.discarded { QUIET } else { 0xb4b4bc };
            u.c.write(rect(r.x + left, r.y, right - r.x - left, tall), text, 14.0, grey(ink), Align::Left);
        }
        // What it unfolds, under it and as wide as it is.
        let mut y = r.y + g.row;
        if asked {
            let h = self.options_tall(i) as i32;
            u.hit(rect(r.x, y, body.w, h), ("unfolded", id), Act::None);
            self.draw_options(u, i, rect(r.x, y, body.w, h));
            y += h
        }
        if let Some(p) = parts {
            let h = self.heard.get(&i.key);
            let d = Deck { id, item: Some(i), player: h.and_then(|h| h.player.as_ref()), nodes: h.map_or(&[], |h| &h.nodes), ink: if over && self.drag.is_none() || i.active { 0xb4b4bc } else { QUIET }, parts: p, flat: self.flat(i) };
            self.draw_deck(u, rect(r.x, y, body.w, self.deck_tall(i) as i32), d)
        }
        // What is on screen has a white edge. Shown together: one continuous edge.
        let edge = if i.shown || here { if i.active || here { WHITE } else { 0x55555e } } else if i.block != logic::Block::Alone { 0x3a3a42 } else { 0 };
        if edge != 0 {
            let w = u.px(3.0);
            u.c.fill(rect(r.x, r.y, w, body.h), grey(edge))
        }
        // Filling line while a row is held over another one, then ready to merge.
        if self.over_key == i.key {
            let part = ((now() - self.over.since) / 500.0).clamp(0.0, 1.0);
            let h = u.px(2.0);
            u.c.fill(rect(r.x, r.bottom() - h, (r.w as f64 * part) as i32, h), grey(WHITE))
        }
        if self.drag.as_ref().is_some_and(|d| d.key == i.key) {
            u.c.things[from..].iter_mut().for_each(|t| pale(&mut t.shape));
        }
        let _ = line;
    }
    fn row_pull(&mut self, i: &Item, p: Pull) {
        match p {
            Pull::Down(x, y) => {
                self.over.start = (x, y);
                // A page opens as soon as the button is down, like the tabs of Chrome. The other rows wait until it is up: what they
                // do moves the rows.
                let quick = i.free() && !i.gap() && !i.active && !self.filled && now() - self.over.clicked < 200.0;
                self.over.before = if quick { self.current().filter(|c| c.key != i.key && c.free()) } else { None };
                if self.over.before.is_some() {
                    (self.over.quick, self.over.far) = (true, false);
                    self.open(i)
                }
            }
            Pull::Move(x, y) => {
                if i.gap() {
                    return;
                }
                let (g, s) = (&self.geo, self.geo.scale);
                let (dx, dy) = ((x - self.over.start.0).abs() / s, (y - self.over.start.1).abs() / s);
                if self.drag.is_none() && (dy > 6.0 || g.broad && dx > 10.0) {
                    self.drag = Some(i.clone())
                }
                if self.drag.is_none() {
                    return;
                }
                let screen = self.screen();
                self.drag_out = (x / s > g.wide + 30.0 && !i.hover).then_some((screen.x + x / s, screen.y + y / s));
                let r = g.spaces;
                let over = if r.h > 0 && r.has(x, y) { self.spaces.get(((x - r.x as f64) / r.w as f64 * self.spaces.len() as f64) as usize).map(|s| s.id.clone()) } else { None };
                let at = (x - g.list.x as f64, y - g.list.y as f64);
                self.drag_move(at.0, at.1, over.unwrap_or_default());
                // Taken out over the screen: the page of before comes back, this one will be put on it or beside it.
                if self.drag_out.is_some() {
                    if let Some(b) = self.over.before.take() { self.open(&b) }
                }
            }
            Pull::Up if self.drag.is_some() => self.drag_end(),
            Pull::Up if self.over.before.take().is_some() => {}
            Pull::Up if self.over.inside => if i.hover && i.active { let a = i.address.clone(); if valid(&a) { self.put_away(&a) } } else { self.open(i) },
            _ => {}
        }
    }
    /// What can be done with a tab. First the side of the screen it takes, with the pages that are there: each drawing is what will be
    /// seen, its own page in white. Then the places it has for itself, and the rest. Every choice always has the same place; the ones
    /// that make no sense for this tab are only dim.
    fn draw_options(&self, u: &mut Ui, i: &Item, r: Rect) {
        let (flat, id, row, gap) = (self.flat(i), key(&i.key), self.geo.row, self.geo.gap);
        // Beside a choice nothing happens: the tab above is not taken.
        u.hit(r, ("unfolded", id), Act::Click(click(|_| {})));
        let place = self.place_of(i);
        let mates: Vec<String> = self.mates_of(i).into_iter().map(|m| m.title).collect();
        let count = mates.len() + 1;
        let names = if mates.len() > 2 { format!("{} and {} others", mates[0], mates.len() - 1) } else { mates.join(" and ") };
        const PLACES: [(&str, &str); 7] = [("left", "Left"), ("right", "Right"), ("up", "Up"), ("down", "Down"), ("alone", "Alone"), ("float", "Float"), ("bar", "Bar")];
        let own = |n: usize| ("place", id.wrapping_add(n as u64));
        let aimed = (0..7).find(|n| u.top(own(*n))).map_or("", |n| PLACES[n].0);
        // With whom, then what the choice under the pointer does, in words.
        let said = match aimed {
            "alone" => "The whole screen".into(),
            "float" => "In front of everything".into(),
            "bar" => "At the bottom of the bar".into(),
            _ if count < 2 => "On the screen now: choose from another tab".into(),
            _ if count > 4 => "Four pages at most on the screen".into(),
            a => format!("{}{names}", match a { "left" => "On the left of ", "right" => "On the right of ", "up" => "Above ", "down" => "Under ", _ => "With " }),
        };
        let say = |u: &mut Ui, r: Rect| { let m = u.px(12.0); u.c.write(rect(r.x + m, r.y, r.w - 2 * m, r.h), &said, 12.0, grey(if aimed.is_empty() { DIM } else { WHITE }), Align::Left); };
        // The one it has now is not a choice: bright, with a line under it, and nothing happens under the pointer.
        let choice = |u: &mut Ui, r: Rect, name: Name, word: &str, on: bool, ok: bool, act: Click| -> (bool, u32) {
            let live = ok && !on && u.top(name);
            let ink = if on || live { WHITE } else if !ok { 0x3a3a42 } else { DIM };
            u.c.fill(r, faint(WHITE, if on { 15 } else if !live { 0 } else if u.held(name) { 36 } else { 18 }));
            if on {
                let t = u.px(2.0);
                u.c.fill(rect(r.x, r.bottom() - t, r.w, t), grey(WHITE))
            }
            let h = u.px(28.0);
            u.c.write(rect(r.x, r.bottom() - h, r.w, h), word, 12.0, grey(ink), Align::Middle);
            u.hit(r, name, if ok && !on { Act::Click(act) } else { Act::None });
            (live, ink)
        };
        let draw_place = |u: &mut Ui, r: Rect, n: usize| {
            let (to, word) = PLACES[n];
            let side = Side::read(to).filter(|_| n < 4);
            let on = place == to;
            let ok = side.is_none() || (2..4).contains(&count) || count == 4 && n < 2;
            let k = i.key.clone();
            let (live, ink) = choice(u, r, own(n), word, on, ok, click(move |b| if let Some(i) = b.find(&k) { b.put_at(&i, to) }));
            let parts = match side { Some(s) => logic::sided(s, count.clamp(2, 4)), None => match to { "alone" => logic::ALONE.to_vec(), "float" => logic::FLOAT.to_vec(), _ => logic::IN_BAR.to_vec() } };
            let (x, y) = (r.x + (r.w - u.px(40.0)) / 2, r.y + (r.h - u.px(45.0)) / 2);
            for p in &parts {
                let [px, py, w, h] = logic::drawn(p, 40.0, 25.0, 1.0);
                let part = rect(x + u.px(px), y + u.px(py), u.px(w), u.px(h));
                // What floats is over the page: a dark line all around it.
                if p.mine && to == "float" {
                    u.c.fill(part.inner(-u.px(1.0)), grey(GROUND))
                }
                let raised = live || on;
                u.c.fill(part, grey(if p.mine { ink } else if p.bar { if raised { 0x7a7a85 } else { 0x5c5c67 } } else if raised { 0x5b5b66 } else { 0x41414a }))
            }
        };
        let share = |n: usize| vec![Cell::Share(1.0); n];
        let mut y = r.y;
        if flat {
            for (n, c) in cells(rect(r.x, y, r.w, row * 2), gap, &share(7)).into_iter().enumerate() { draw_place(u, c, n) }
            y += row * 2
        } else {
            let h = u.px(24.0);
            say(u, rect(r.x, y, r.w, h));
            y += h;
            let h = row * 2 - u.px(8.0);
            for (n, c) in cells(rect(r.x, y, r.w, h), gap, &share(4)).into_iter().enumerate() { draw_place(u, c, n) }
            y += h;
            let h = row * 3 - (y - r.y) + row;
            for (n, c) in cells(rect(r.x, y, r.w, h), gap, &[Cell::Share(2.0), Cell::Share(1.0), Cell::Share(1.0)]).into_iter().enumerate() { draw_place(u, c, n + 4) }
            y += h
        }
        let mut all = cells(rect(r.x, y, r.w, row - gap), gap, &if flat { [vec![Cell::Share(3.0)], share(4)].concat() } else { share(4) });
        if flat {
            say(u, all.remove(0))
        }
        let sleepy = i.tab() && !i.pane && !i.audible && !i.discarded;
        for (n, ((what, word, ok), c)) in [("pin", if i.locked { "Unpin" } else { "Pin" }, true), ("duplicate", "Duplicate", i.tab()), ("sleep", "Sleep", sleepy), ("space", "New space", true)].into_iter().zip(all).enumerate() {
            let own = i.clone();
            choice(u, c, ("ask", id.wrapping_add(n as u64)), word, false, ok, click(move |b| {
                b.options.clear();
                match what {
                    "pin" => b.set_pin(&own, !own.locked),
                    "duplicate" => b.send(json!({"op": "duplicate_tab", "id": own.id})),
                    "sleep" => b.send(json!({"op": "discard_tab", "id": own.id})),
                    _ => b.new_space(Some(own.key.clone())),
                }
            }));
        }
        y += row;
        let others = self.other_spaces(i);
        for (s, c) in others.iter().zip(cells(rect(r.x, y, r.w, row), gap, &share(others.len()))) {
            let (own, to) = (i.clone(), s.id.clone());
            choice(u, c, ("to-space", id ^ key(&s.id)), &format!("To {}", s.name), false, true, click(move |b| {
                b.options.clear();
                b.move_to_space(&own, &to)
            }));
        }
    }
    /// What a row plays, right under it, in the same block: a line with its buttons and its volume, and a line with the moment it is at
    /// when it has an end. A program that only makes sound has the volume alone. Quiet while its row is behind.
    pub fn draw_deck(&self, u: &mut Ui, r: Rect, d: Deck) {
        let (row, gap) = (self.geo.row, self.geo.gap);
        let sound = d.item.and_then(|i| i.sound.clone());
        let inside = sound.as_ref().is_some_and(|s| s.playing.is_some());
        let (tab, id) = (d.item.is_some_and(|i| i.tab()), d.id);
        let number = d.item.map_or(0, |i| i.id);
        let going = if inside { sound.as_ref().unwrap().playing == Some(true) } else { d.player.is_some_and(|p| p.playing) };
        let length = if inside { sound.as_ref().unwrap().duration.max(0.0) } else { d.player.map_or(0.0, |p| p.length) };
        let at = |time: f64, since: f64, rate: f64| (time + if going { ((now() - since) / 1000.0).max(0.0) * rate } else { 0.0 }).clamp(0.0, length.max(0.0));
        let place = if length <= 0.0 { 0.0 } else if let Some(s) = sound.as_ref().filter(|_| inside) { at(s.time, s.at, s.rate) } else { d.player.map_or(0.0, |p| at(p.position, p.at, p.rate)) };
        let movable = length > 0.0 && (inside || d.player.is_some_and(|p| p.seek));
        let by_player = !tab && d.player.is_some_and(|p| p.volume.is_some() && p.control);
        let go: Rc<dyn Fn(&mut Bar, f64)> = { let p = d.player.cloned(); Rc::new(move |b, to| if inside { b.set_sound(number, json!({"time": to})) } else if let Some(p) = &p { b.play_at(p, to) }) };
        let moment = |u: &mut Ui, r: Rect, name: Name| {
            let go = go.clone();
            u.track(r, name, Track { to: length.max(1.0), notch: 10.0, fixed: !movable, value: place, ink: d.ink, ..Track::default() }, Rc::new(move |b, v, end| if end { go(b, v) }))
        };
        let stamp = |shown: f64| format!("{} / {}", logic::clock(shown), logic::clock(length.max(1.0)));
        let beside = d.flat && length > 0.0;
        let under = !d.flat && length > 0.0;
        // The volume is the one of the video itself, the same slider as in its page. Without one, the volume of the program.
        let step = u.px(if (r.w as f64) < 300.0 * u.c.scale { 26.0 } else { 31.0 });
        let wide = u.c.width(&stamp(length), 11.0, Kind::Digits) + u.px(20.0);
        let mut all: Vec<(&'static str, Cell)> = Vec::new();
        if d.parts.buttons { all.extend(["back", "play", "next"].map(|k| (k, Cell::Own(step)))) }
        if movable { all.extend(["-10", "+30"].map(|k| (k, Cell::Own(step)))) }
        if beside { all.extend([("space", Cell::Own(u.px(8.0))), ("moment", Cell::Share(2.0)), ("stamp", Cell::Own(wide))]) }
        if d.parts.strip { all.extend([("mute", Cell::Own(step)), ("volume", Cell::Share(1.0)), ("number", Cell::Own(u.px(36.0)))]) }
        let line = rect(r.x, r.y, r.w, row - if under { 0 } else { gap });
        let spots = cells(line, gap, &all.iter().map(|a| a.1).collect::<Vec<_>>());
        let (off, value) = (
            d.item.is_some_and(|i| i.muted) || match &sound { Some(s) => s.muted, None => !tab && !by_player && d.nodes.first().is_some_and(|n| n.muted) },
            match &sound { Some(s) => s.volume, None if by_player => d.player.and_then(|p| p.volume).unwrap_or(0.0) * 100.0, None => d.nodes.first().map_or(0.0, |n| n.volume * 100.0) },
        );
        let steps = sound.as_ref().is_some_and(|s| s.steps);
        let (mut shown_at, mut shown_value, mut awake, mut wake) = (place, value, false, false);
        for (n, ((what, _), c)) in all.iter().zip(spots).enumerate() {
            let name: Name = ("deck", id.wrapping_add(n as u64));
            let key_of = |sign: &'static str, size: f64, ok: bool| Tool { sign, size, off: !ok, idle: d.ink, bare: true, ..Tool::default() };
            let p = d.player.cloned();
            let skip = |by: i64, word: &'static str| { let p = p.clone(); click(move |b| match &p { Some(p) => b.play(p, word), None => b.set_sound(number, json!({"step": by})) }) };
            match *what {
                "back" => u.tool(c, name, key_of("skip-back", 16.0, d.player.map_or(inside && steps, |p| p.previous)), skip(-1, "Previous")),
                "next" => u.tool(c, name, key_of("skip-forward", 16.0, d.player.map_or(inside && steps, |p| p.next)), skip(1, "Next")),
                "play" => u.tool(c, name, key_of(if going { "pause" } else { "play" }, 18.0, inside || d.player.is_some_and(|p| p.toggle)), click(move |b| if inside { b.set_sound(number, json!({"play": !going})) } else if let Some(p) = &p { b.play(p, "PlayPause") })),
                "-10" | "+30" => {
                    let (by, go) = (if *what == "+30" { 30.0 } else { -10.0 }, go.clone());
                    u.tool(c, name, Tool { word: if by > 0.0 { "+30" } else { "\u{2212}10" }, idle: d.ink, bare: true, ..Tool::default() }, click(move |b| go(b, (place + by).min(length - 1.0).max(0.0))))
                }
                "moment" => (shown_at, awake) = moment(u, c, name),
                "stamp" => drop(u.c.write_as(c, &stamp(shown_at), 11.0, Kind::Digits, grey(if awake { WHITE } else { d.ink }), Align::Middle)),
                "mute" => {
                    let (silent, nodes, s) = (d.item.is_some_and(|i| i.muted) || tab && sound.is_none(), d.nodes.to_vec(), sound.as_ref().map(|s| s.muted));
                    u.tool(c, name, key_of(if off { "volume-x" } else { "volume-2" }, 16.0, true), click(move |b| if silent { b.send(json!({"op": "mute_tab", "id": number})) } else if let Some(m) = s { b.set_sound(number, json!({"mute": !m})) } else if let Some(m) = nodes.first().map(|n| !n.muted) { b.loud(&nodes, None, Some(m)) }))
                }
                "volume" => {
                    let (nodes, page) = (d.nodes.to_vec(), sound.is_some());
                    (shown_value, wake) = u.track(c, name, Track { value, off, ink: d.ink, ..Track::default() }, Rc::new(move |b, v, end| match &p {
                        // (the last value is told once more when it is let go: it was told already)
                        _ if end => {}
                        _ if page => b.set_sound(number, json!({"volume": v.round() as i64})),
                        Some(p) if by_player => b.play_loud(p, v / 100.0),
                        _ => b.loud(&nodes, Some(v / 100.0), Some(false)),
                    }))
                }
                "number" => {
                    let m = u.px(10.0);
                    u.c.write_as(rect(c.x, c.y, c.w - m, c.h), &format!("{shown_value:.0}"), 11.0, Kind::Digits, grey(if wake { WHITE } else if off { 0x4a4a53 } else { d.ink }), Align::Right);
                }
                _ => {}
            }
        }
        // The moment it is at, alone on its line when there is no room beside the buttons.
        if under {
            let c = cells(rect(r.x, r.y + row, r.w, row - gap), gap, &[Cell::Own(u.px(12.0)), Cell::Share(1.0), Cell::Own(wide)]);
            let (at, awake) = moment(u, c[1], ("deck", id.wrapping_add(20)));
            u.c.write_as(c[2], &stamp(at), 11.0, Kind::Digits, grey(if awake { WHITE } else { d.ink }), Align::Middle);
        }
    }
    /// The volume of the program itself.
    pub fn loud(&mut self, nodes: &[Stream], volume: Option<f64>, muted: Option<bool>) {
        for n in nodes {
            let was = self.streams.iter().find(|s| s.id == n.id).map(|s| s.muted);
            self.sounds.stream(n, volume, muted.filter(|m| Some(*m) != was));
            if let Some(s) = self.streams.iter_mut().find(|s| s.id == n.id) {
                (s.volume, s.muted) = (volume.unwrap_or(s.volume), muted.unwrap_or(s.muted))
            }
        }
        self.refresh()
    }

    // ---- Dragging ------------------------------------------------------------------------------
    /// Where the dragged row will land.
    fn draw_drag(&self, u: &mut Ui) {
        let Some(m) = self.drop_mark.filter(|_| self.drag.is_some() && self.merge_key.is_empty() && self.over_space.is_empty() && self.drag_out.is_none() && !self.over_low) else { return };
        let l = self.geo.list;
        let y = l.y + ((m.y - self.scroll) as i32).clamp(0, (l.h - 2).max(0));
        let r = rect(l.x + m.x as i32, y, m.w as i32, m.h as i32);
        if m.framed {
            u.c.fill(r, faint(WHITE, 0x33));
            let t = u.px(2.0);
            u.c.border(r, t, grey(WHITE))
        } else {
            u.c.fill(r, grey(WHITE))
        }
    }
    /// Alt+Tab: the rows from the one last seen, as many as there is room for around the one that is chosen.
    pub fn draw_walk(&self, u: &mut Ui, r: Rect, w: &Walk) {
        u.c.fill(r, grey(GROUND));
        let edge = u.px(1.0);
        let (r, h) = (r.inner(edge), u.px(WALK_ROW));
        let most = ((r.h + u.gap) / (h + u.gap)).max(1) as usize;
        let rows: Vec<(usize, &Item)> = w.keys.iter().enumerate().filter_map(|(n, k)| Some((n, self.items.iter().find(|i| i.key == *k)?))).collect();
        let at = rows.iter().position(|(n, _)| *n == w.at).unwrap_or(0);
        for (n, (own, i)) in rows.iter().skip((at + 1).saturating_sub(most)).take(most).enumerate() {
            let (own, chosen) = (*own, *own == w.at);
            let line = rect(r.x, r.y + n as i32 * (h + u.gap), r.w, h);
            let name = ("walk", key(&i.key));
            u.c.fill(line, grey(if chosen { 0x32323b } else if u.over(name) { 0x26262d } else { ROW }));
            if chosen {
                let w = u.px(3.0);
                u.c.fill(rect(line.x, line.y, w, h), grey(WHITE))
            }
            self.draw_picture(u, i, rect(line.x + u.px(14.0), line.y, u.px(16.0), h));
            let left = u.px(42.0);
            u.c.write(rect(line.x + left, line.y, line.w - left - u.px(14.0), h), &i.title, 14.0, grey(if chosen { WHITE } else { 0xb4b4bc }), Align::Left);
            u.hit(line, name, Act::Click(click(move |b| {
                if let Some(w) = &mut b.walk { w.at = own }
                b.tab_end()
            })))
        }
        u.c.border(rect(r.x - edge, r.y - edge, r.w + 2 * edge, r.h + 2 * edge), edge, grey(0x3a3a42))
    }
    /// The row itself under the pointer.
    fn draw_dragged(&self, u: &mut Ui) {
        let Some(i) = &self.drag else { return };
        let g = &self.geo;
        let w = if g.broad { g.list.w / 2 } else { g.list.w };
        let r = rect(g.list.x + (self.drag_at.0 as i32 - w / 2).clamp(0, g.list.w - w), g.list.y + self.drag_at.1 as i32 - g.row / 2, w, g.row);
        u.c.fill(r, faint(0x2b2b33, 0xe6));
        let m = u.px(35.0);
        self.draw_picture(u, i, rect(r.x + u.px(10.0), r.y, u.px(16.0), r.h));
        u.c.write(rect(r.x + m, r.y, r.w - m, r.h), if self.drag_out.is_some() { "Float here" } else { &i.title }, 12.0, grey(WHITE), Align::Left);
    }

    // ---- What can be opened ---------------------------------------------------------------------
    /// Enter takes the marked row, arrows move the mark.
    fn draw_choices(&self, u: &mut Ui) {
        let l = self.geo.list;
        let (h, all) = (u.px(30.0), self.choices.len() as i32);
        // The empty part of the list leaves it.
        let more = (all * (h + u.gap) - u.gap - l.h).max(0);
        let scroll = self.pages.scrolled("results", more);
        u.hit_as(l, ("results", 0), Act::Click(Rc::new(|b, _| b.end_edit())), Some(scroller("results", more)), Cursor::Default);
        for (n, c) in self.choices.iter().enumerate() {
            let r = rect(l.x, l.y + n as i32 * (h + u.gap) - scroll, l.w, h);
            if r.bottom() <= l.y || r.y >= l.bottom() {
                continue;
            }
            let ready = |id: &str| match id { "google-chrome" => Some(self.online), "foot" => Some(self.terminal_ready), _ => None };
            let (mut sign, mut icon, mut value, mut text) = ("", String::new(), c.value.clone(), c.text.clone());
            match &c.pick {
                Pick::App(a) => {
                    icon = if a.icon.is_empty() { "application-x-executable".into() } else { a.icon.clone() };
                    value = match ready(&a.id) { None => "", Some(true) => "ready", Some(false) => "stopped" }.into()
                }
                Pick::Open(i) => {
                    icon = self.picture(i);
                    sign = if icon.is_empty() { "globe" } else { "" };
                    value = self.spaces.iter().filter(|_| self.spaces.len() > 1).find(|s| self.home_of.get(&i.key) == Some(&s.id)).map_or("open".into(), |s| s.name.clone())
                }
                Pick::Do(a) => {
                    sign = a.glyph;
                    if a.power && self.pending_power == a.id { text = "Press Enter to confirm".into() }
                }
                Pick::New => sign = "plus",
                Pick::Ask(_) => sign = "message-circle",
                Pick::Talk => (sign, value) = ("message-circle", "Claude".into()),
                Pick::File(f) => (sign, value) = (if f.project { "code" } else { "file" }, f.place.rsplit('/').next().unwrap_or("").into()),
                Pick::Sum => (sign, value) = ("calculator", "copy".into()),
                Pick::Web { search, .. } => sign = if *search { "search" } else if c.key != "web" { "history" } else { "globe" },
            }
            let own = c.clone();
            u.line(r, ("choice", key(&c.key)), Line { text: &text, sign, icon: &icon, value: &value, marked: n as i64 == self.choice, ..Line::default() }, click(move |b| b.choose(&own)))
        }
    }
    /// Questions to Claude and their answers, under the field they were typed in.
    fn draw_talk(&self, u: &mut Ui) {
        let (Some(t), l) = (&self.talk, self.geo.list) else { return };
        let more = (self.pages.talk_tall - l.h).max(0);
        // Follows the answer while it is being written.
        let scroll = if t.busy { more } else { self.pages.scrolled("answer", more) };
        u.hit_as(l, ("answer", 0), Act::None, Some(scroller("answer", more)), Cursor::Default);
        let (m, w) = (u.px(12.0), l.w - 2 * u.px(12.0));
        let mut y = l.y - scroll;
        for (n, (question, answer)) in t.turns.iter().enumerate() {
            let last = n + 1 == t.turns.len();
            y += m;
            y += u.c.paragraph(rect(l.x + m, y, w, 1), question, 12.0, Kind::Plain, grey(DIM), 200) + u.px(4.0);
            y += if answer.is_empty() { u.c.paragraph(rect(l.x + m, y, w, 1), if last && t.busy { &t.doing } else { "" }, 14.0, Kind::Plain, grey(QUIET), 3) } else { super::said::draw(u, rect(l.x + m, y, w, 1), answer) };
            y += u.px(8.0)
        }
        if !t.busy {
            let h = u.px(28.0);
            let own = if t.id.is_empty() { 1 } else { 2 };
            let c = cells(rect(l.x, y, l.w, h), u.gap, &vec![Cell::Share(1.0); own]);
            let answer = t.turns.last().map_or(String::new(), |t| t.1.clone());
            u.line(c[0], ("talk-copy", 0), Line { sign: "copy", text: "Copy", ..Line::default() }, click(move |b| {
                b.end_edit();
                b.run(&["wl-copy", "--", &answer])
            }));
            if own > 1 {
                u.line(c[1], ("talk-on", 0), Line { sign: "terminal", text: "In a terminal", ..Line::default() }, click(|b| b.talk_on()))
            }
            y += h
        }
        self.pages.seen_talk.set(y + scroll - l.y)
    }

    // ---- At the bottom ---------------------------------------------------------------------------
    /// Notifications have their own place at the bottom, and take none when there are none. A new one is unfolded for a few seconds
    /// (the pointer holds it), then stays as one line until it is removed.
    fn draw_bottom(&self, u: &mut Ui) {
        let g = &self.geo;
        if g.notes_head.h > 0 {
            let r = g.notes_head;
            let name = ("notes-head", 0);
            u.hit(r, name, Act::Click(click(|b| b.show("notes"))));
            let (m, w) = (u.px(8.0), u.px(30.0));
            let text = if self.notes.len() > 3 { format!("Notifications · {}", self.notes.len()) } else { "Notifications".into() };
            u.c.write(rect(r.x + m, r.y, r.w - m, r.h), &text, 11.0, grey(if u.top(name) { WHITE } else { QUIET }), Align::Left);
            u.glyph(rect(r.right() - w, r.y, w, r.h), ("notes-clear", 0), "trash-2", 15.0, QUIET, click(|b| b.notes_clear()))
        }
        for (id, r, small) in &g.notes {
            if let Some(n) = self.notes.iter().find(|n| n.id == *id) {
                self.draw_note(u, n, *r, *small, 3)
            }
        }
        if g.undo.h > 0 {
            // A page was closed: one click brings it back.
            let text = self.closed.last().map_or(String::new(), |c| c.title.clone());
            u.line(g.undo, ("undo", 0), Line { sign: "undo-2", text: &text, value: "undo", ground: BLOCK, ..Line::default() }, click(|b| b.undo_close()))
        }
        if g.put_here.h > 0 {
            u.c.fill(g.put_here, grey(if self.over_low { 0x3a3a42 } else { BLOCK }));
            if self.expanded {
                u.c.write(g.put_here, "Show in the bar", 13.0, grey(if self.over_low { WHITE } else { 0xa5a5ae }), Align::Middle);
            }
        }
        // The stack of the bar: its rows, and the page of the one that is chosen.
        if g.glue.h > 0 {
            let more = g.glue_lay.height - g.glue.h as f64;
            u.c.clip = g.glue;
            if more > 0.0 {
                u.hit_as(g.glue, ("glue", 0), Act::None, Some(Rc::new(move |b, _, by| b.glue_scroll = (b.glue_scroll + by * b.geo.scale).clamp(0.0, more).round())), Cursor::Default)
            }
            for i in self.glued() {
                if let Some(p) = g.glue_lay.rows.get(&i.key) {
                    let r = rect(g.glue.x + p.x as i32, g.glue.y + (p.y - self.glue_scroll) as i32, p.w as i32, (g.row as f64 + p.extra) as i32);
                    self.draw_row(u, i, r, p.cut, p.down)
                }
            }
            if let Some(m) = self.low_mark {
                let h = u.px(2.0);
                u.c.fill(rect(g.glue.x + m.x as i32, g.glue.y + (m.y - self.glue_scroll) as i32, m.w as i32, h), grey(WHITE))
            }
        }
    }
    /// One notification, drawn in the bar, never over the screen: click opens it, the cross removes it.
    pub fn draw_note(&self, u: &mut Ui, n: &super::session::Note, r: Rect, small: bool, lines: usize) {
        let (name, cross) = (("note", n.id as u64), ("note-close", n.id as u64));
        let over = u.over(name);
        let id = n.id;
        let whole = u.c.clip;
        u.c.clip = whole.cut(&r);
        u.c.fill(r, grey(if over { 0x1f1f25 } else { 0x141418 }));
        // White until it has been left alone for a while.
        let edge = u.px(2.0);
        u.c.fill(rect(r.x, r.y, edge, r.h), grey(if n.urgent || !small { WHITE } else { 0x3a3a42 }));
        u.hit(r, name, Act::Click(click(move |b| b.open_note(id))));
        let (line, corner) = (u.px(28.0), u.px(30.0));
        let spot = rect(r.x + u.px(8.0), r.y, u.px(16.0), line);
        // Only pictures handed over by the program itself; nothing is fetched.
        let source = if n.image.starts_with("file:") || n.image.starts_with('/') { n.image.clone() } else if !n.icon.is_empty() { format!("?{}", n.icon) } else { format!("?{}", if n.entry.is_empty() { n.app.to_lowercase() } else { n.entry.clone() }) };
        let side = u.px(16.0);
        let raw = n.raw.as_ref().and_then(|p| self.icons.borrow_mut().raw(&format!("note{}-{}", n.id, n.came), p, side, side));
        if let Some(i) = raw { u.c.image(&i, spot.x, spot.y + (line - side) / 2, 255) } else if !u.icon(spot, source.trim_start_matches("?file://"), 16.0, 255) { u.c.sign(spot, "bell", 16.0, grey(QUIET)) }
        let body = plain_words(&n.body);
        let title = if n.title.is_empty() { &n.app } else { &n.title };
        let (left, end) = (r.x + u.px(30.0), r.right() - corner);
        let own = u.c.width(title, 12.0, Kind::Bold).min(if small && !body.is_empty() { (end - left) * 3 / 5 } else { end - left - u.px(4.0) });
        u.c.write_as(rect(left, r.y, own, line), title, 12.0, Kind::Bold, grey(if small && !over { IDLE } else { WHITE }), Align::Left);
        if small {
            let x = left + own + u.px(7.0);
            u.c.write(rect(x, r.y, end - x - u.px(4.0), line), &body.split_whitespace().collect::<Vec<_>>().join(" "), 11.0, grey(0x77777f), Align::Left);
        }
        let age = logic::ago(now() - n.came);
        if over || age.is_empty() {
            u.glyph(rect(end, r.y, corner, line), cross, "x", 16.0, IDLE, click(move |b| b.note_gone(id, 2)))
        } else {
            let m = u.px(8.0);
            u.c.write_as(rect(end, r.y, corner - m, line), &age, 11.0, Kind::Digits, grey(QUIET), Align::Right);
        }
        if !small {
            let w = r.right() - u.px(8.0) - left;
            let mut y = r.y + u.px(25.0);
            if !body.is_empty() {
                y += u.c.paragraph(rect(left, y, w, 1), &body, 11.0, Kind::Plain, grey(0xa5a5ae), lines) + u.px(2.0)
            }
            let (mut x, h) = (left, u.px(22.0));
            for (k, (act, word)) in n.actions.iter().filter(|a| a.0 != "default" && !a.1.is_empty()).enumerate() {
                let own = u.c.width(word, 11.0, Kind::Bold);
                if x > left && x + own > left + w {
                    (x, y) = (left, y + h)
                }
                let (name, act) = (("note-act", (n.id as u64) << 8 | k as u64), act.clone());
                let spot = rect(x, y, own.min(w), h);
                u.c.write_as(spot, word, 11.0, Kind::Bold, grey(if u.top(name) { WHITE } else { 0xd4d4da }), Align::Left);
                u.hit(spot, name, Act::Click(click(move |b| b.note_act(id, &act))));
                x += own + u.px(14.0)
            }
        }
        u.c.clip = whole
    }
    pub fn notes_clear(&mut self) {
        self.notes.iter().map(|n| n.id).collect::<Vec<_>>().into_iter().for_each(|id| self.note_gone(id, 2))
    }
    fn tray_press(&mut self, e: &Entry, button: u8, at: (f64, f64)) {
        let s = self.screen();
        let (x, y) = (s.x + at.0, s.y + at.1);
        match e.old {
            Some(id) => {
                // Windows programs open on a double click, one click of the bar is enough.
                if button == 3 { self.menu_due = now() }
                self.x11.click(id, button, x.round() as i16, y.round() as i16, if button == 1 { 2 } else { 1 })
            }
            None => self.entry_press(e, button, x, y),
        }
    }
}
pub struct Deck<'a> {
    pub id: u64,
    pub item: Option<&'a Item>,
    pub player: Option<&'a Player>,
    pub nodes: &'a [Stream],
    pub ink: u32,
    pub parts: Parts,
    pub flat: bool,
}

fn px(scale: f64, v: f64) -> i32 {
    (v * scale).round() as i32
}
fn px2(scale: f64, v: f64) -> f64 {
    (v * scale).round()
}
/// Only pictures that are written in the page's own answer; the bar asks the network for none.
pub fn embedded(u: &str) -> bool {
    u.strip_prefix("data:image/").and_then(|r| r.split_once(";base64,")).is_some_and(|(kind, _)| ["png", "jpeg", "webp", "gif", "x-icon", "vnd.microsoft.icon"].contains(&&*kind.to_lowercase()))
}
fn logic_same(class: &str, name: &str) -> bool {
    !class.is_empty() && find::same_app(class, name)
}
/// The words of a notification, without the marks some programs put in them.
pub fn plain_words(t: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    let ended: Vec<bool> = { let mut seen = false; let mut v: Vec<bool> = t.chars().rev().map(|c| { seen |= c == '>'; seen }).collect(); v.reverse(); v };
    for (c, closes) in t.chars().zip(ended) {
        match c {
            '<' if !inside && closes => inside = true,
            '>' if inside => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")].iter().fold(out, |t, (a, b)| t.replace(a, b)).trim().to_string()
}
pub fn note_tall(c: &mut Canvas, n: &super::session::Note, wide: i32, lines: usize) -> i32 {
    let w = wide - c.px(38.0);
    let body = plain_words(&n.body);
    // All of it is rounded once: the lines between notifications stay where they were.
    let mut h = 30.0 * c.scale;
    if !body.is_empty() {
        let style = c.style(11.0, Kind::Plain);
        let (up, down) = c.text.heights(style);
        let count = c.paragraph(rect(0, 0, w, 0), &body, 11.0, Kind::Plain, 0, lines) / (up + down).ceil() as i32;
        h += 2.0 * c.scale + count as f64 * (up + down) as f64
    }
    let (mut x, mut rows) = (0, 0);
    for (_, word) in n.actions.iter().filter(|a| a.0 != "default" && !a.1.is_empty()) {
        let own = c.width(word, 11.0, Kind::Bold);
        if rows == 0 || x > 0 && x + own > w { (x, rows) = (0, rows + 1) }
        x += own + c.px(14.0)
    }
    if rows > 0 { h += (2.0 + 22.0 * rows as f64) * c.scale }
    h.round() as i32
}
pub fn scroller(name: &'static str, more: i32) -> Rc<dyn Fn(&mut Bar, bool, f64)> {
    Rc::new(move |b, _, by| {
        let to = b.pages.scrolled(name, more) + (by * b.geo.scale).round() as i32;
        b.pages.scroll.insert(name, to.clamp(0, more));
    })
}
/// What is being dragged is left behind like a shadow of itself.
fn pale(s: &mut Shape) {
    let less = |c: u32| ((c >> 24) * 35 / 100) << 24 | c & 0xffffff;
    match s {
        Shape::Fill(c) | Shape::Text { color: c, .. } => *c = less(*c),
        Shape::Image { alpha, .. } => *alpha = (*alpha as u32 * 35 / 100) as u8,
    }
}
