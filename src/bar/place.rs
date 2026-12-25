//! Where pages go: together, floating, in the bar; and what the compositor is asked for that.
use super::bar::*;
use super::logic::{self, Area, Corner, Held, Item, Line, Side, Win};
use serde_json::{json, Value};


fn layout_call(side: Side) -> String {
    let name = match side { Side::Up => "top", Side::Down => "bottom", s => s.name() };
    format!("hl.dsp.layout(\"orientation{name}\")")
}
fn master_calls(n: i64) -> Vec<String> {
    vec![format!("hl.dsp.layout(\"{}\")", if n > 0 { "addmaster" } else { "removemaster" }); n.unsigned_abs() as usize]
}
fn swap_call(s: &(String, String)) -> String {
    format!("hl.dsp.window.swap({{{},target=\"address:{}\"}})", win(&s.0), s.1)
}
fn share_call(ratio: f64) -> String {
    format!("hl.dsp.layout(\"mfact exact {ratio:.4}\")")
}
fn tag(address: &str, mark: &str) -> String {
    format!("hl.dsp.window.tag({{tag=\"{mark}\",{}}})", win(address))
}
fn pin(address: &str, on: bool) -> String {
    format!("hl.dsp.window.pin({{action=\"{}\",{}}})", if on { "enable" } else { "disable" }, win(address))
}
fn float(address: &str, on: bool) -> String {
    format!("hl.dsp.window.float({{action=\"{}\",{}}})", if on { "enable" } else { "disable" }, win(address))
}
fn size_call(address: &str, w: f64, h: f64) -> String {
    format!("hl.dsp.window.resize({{x={w},y={h},{}}})", win(address))
}
fn at_call(address: &str, x: f64, y: f64) -> String {
    format!("hl.dsp.window.move({{x={x},y={y},{}}})", win(address))
}
/// Chrome is told that it is full screen, so that it hides its own tabs; its window keeps its place.
pub fn strip_call(address: &str) -> String {
    client_call(address, 2)
}
/// What the program itself believes: 2, that it has the whole screen; 0, that it does not.
fn client_call(address: &str, full: u8) -> String {
    format!("hl.dsp.window.fullscreen_state({{internal=0,client={full},action=\"set\",{}}})", win(address))
}
fn over_calls(address: &str, on: bool) -> Vec<String> {
    if on { vec![tag(address, "+over"), pin(address, true), format!("hl.dsp.window.alter_zorder({{mode=\"top\",{}}})", win(address))] } else { vec![pin(address, false), tag(address, "-over")] }
}
pub const RIM: f64 = 8.0;
/// How long Chrome is left without a key nor a move of the pointer, in milliseconds (hush()): it writes over the page after 15 minutes.
/// (VANTA_HUSH: another length, for the trials)
static HUSH: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| crate::env("VANTA_HUSH").and_then(|t| t.parse().ok()).unwrap_or(600_000.0));
pub const HEAD: f64 = 28.0;
/// Around a floating page: its frame, with a head.
fn framed(r: Area) -> Area {
    Area { x: r.x + RIM, y: r.y + HEAD, w: r.w - RIM * 2.0, h: r.h - HEAD - RIM }
}

impl Bar {
    pub fn change(&mut self, address: &str, f: impl FnOnce(&mut Win)) {
        self.windows_text.clear();
        if let Some(w) = self.windows.iter_mut().find(|w| w.address == address) {
            f(w)
        }
    }
    /// Update the list at once; the compositor confirms a moment later.
    fn put_in(&mut self, address: &str, view: i64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.address == address) {
            (w.view, w.view_name) = (view, view.to_string())
        }
    }
    // ---- A window for each page ------------------------------------------------------------
    /// Give a page its own native window (no reload), then continue with its address. small: one without tabs, which may be
    /// narrow (an extension older than 3.6 does not know them).
    pub fn own_window(&mut self, item: &Item, small: bool, done: Done) {
        if !item.tab() {
            return done(self, item.address.clone());
        }
        let Some((window, popup)) = self.tabs.iter().find(|t| t.id == item.id).map(|t| (t.window, t.popup)) else { return };
        let change = small && !popup;
        if !change && self.tabs.iter().filter(|t| t.window == window).count() == 1 {
            if let Some(a) = self.map.get(&window).filter(|a| valid(a)).cloned() {
                done(self, a)
            }
            return;
        }
        self.await_window(Some((item.id, window)), done);
        self.send(json!({"op": "split_tab", "id": item.id, "small": change}))
    }
    pub fn await_window(&mut self, tab: Option<(i64, i64)>, done: Done) {
        self.detaching = Some(Detaching { known: self.windows.iter().map(Win::identity).collect(), tab, placed: String::new(), done });
        self.clock.restart(T::DetachEnd, 5000)
    }
    pub fn settle_detach(&mut self) {
        let Some(d) = &self.detaching else { return };
        let mut moved = None;
        if let Some((id, window)) = d.tab {
            match self.tabs.iter().find(|t| t.id == id).map(|t| t.window).filter(|w| *w != window) {
                Some(w) => moved = Some(w),
                None => return,
            }
        }
        let Some(w) = self.windows.iter().find(|w| w.chrome() && !d.known.contains(&w.identity())) else { return };
        let a = w.address.clone();
        // It was the window kept ready: it gets a view of its own first, unseen, like a window that has just been opened.
        if w.view_name == "special:spare" {
            if d.placed != a {
                self.detaching.as_mut().unwrap().placed = a.clone();
                self.dispatch(vec![move_call(&a, EMPTY, false), strip_call(&a)]);
                self.clock.restart(T::Read, 4)
            }
            return;
        }
        let d = self.detaching.take().unwrap();
        if let Some(w) = moved {
            self.map.insert(w, a.clone());
        }
        (d.done)(self, a)
    }

    // ---- Pages shown together ----------------------------------------------------------------
    /// While a side is being given the grid is left alone; it is checked again just after, even if nothing has moved since.
    fn calm_yet(&mut self) -> bool {
        self.fit_late = now() - self.settling < 200.0;
        !self.fit_late
    }
    /// What gives a side to a page in this view, there already or just moved in: the calls, and the list in the same order.
    /// ratio: share of the part on the left, or above.
    fn side_calls(&mut self, view: i64, item: &Item, address: &str, side: Side, ratio: Option<f64>) -> Vec<String> {
        let s = logic::give_side(&self.windows, view, address, side, &self.turned);
        let key = |a: &String| {
            if a == address { return Some(item.key.clone()) }
            let own = self.all.iter().filter(|i| i.view == Some(view) || i.key == item.key).find(|i| i.address == *a);
            own.or(self.all.iter().find(|i| i.address == *a)).map(|i| i.key.clone())
        };
        let keys: Vec<String> = s.list.iter().filter_map(key).collect();
        self.order = logic::gathered(&self.order, &keys, &item.key);
        self.turned.insert(view, s.way.far());
        self.settling = now();
        let mut calls = vec![layout_call(s.way)];
        calls.extend(master_calls(s.masters));
        calls.extend(s.swaps.iter().map(swap_call));
        if let Some(r) = ratio.filter(|_| s.list.len() <= 3) {
            calls.push(share_call(if s.way.far() { 1.0 - r } else { r }))
        }
        calls
    }
    pub fn settled(&mut self) {
        self.settled_left = 4;
        self.clock.restart(T::Settled, 80)
    }
    /// A page of a group takes this side of the screen; the others share the rest.
    pub fn settle(&mut self, item: &Item, side: Side, ratio: Option<f64>) {
        let Some(view) = item.view.filter(|_| valid(&item.address)) else { return };
        let mut calls = vec![focus_call(&item.address)];
        calls.extend(self.side_calls(view, item, &item.address, side, ratio));
        self.dispatch(calls);
        self.refresh();
        self.settled()
    }
    /// The same for a page that is not on the screen yet: it joins `target`. (the one that comes leaves its window first: the page
    /// on the screen does not move)
    pub fn settle_beside(&mut self, target: &Item, item: &Item, side: Side) {
        if target.key == item.key || self.detaching.is_some() || self.full(target.view, Some(&item.key)) {
            return;
        }
        let (target, item) = (target.clone(), item.clone());
        self.own_window(&item.clone(), false, Box::new(move |s, b| {
            s.own_window(&target.clone(), false, Box::new(move |s, a| {
                let Some(view) = s.win_at(&a).map(|w| w.view).filter(|_| a != b) else { return };
                let calls = s.side_calls(view, &item, &b, side, Some(0.5));
                // The compositor puts a third page first when the first of the two has the focus, last otherwise: always last.
                let pair: Vec<String> = logic::columns_in(&s.windows, view, &s.turned).all().iter().map(|w| w.address.clone()).collect();
                s.put_in(&b, view);
                let mut all = if pair.len() == 2 { vec![focus_call(&pair[1])] } else { Vec::new() };
                all.extend([move_call(&b, &view.to_string(), true), focus_call(&b)]);
                all.extend(calls);
                s.dispatch(all);
                s.refresh();
                s.settled()
            }))
        }))
    }
    /// Exchanges the current page with the one beside it: the list first, the screen follows.
    pub fn exchange(&mut self, by: i64) {
        let Some(now) = self.current().filter(|i| i.view.is_some() && i.free()) else { return };
        let Some(a) = logic::sideways(&self.windows, &now.address, by).map(|w| w.address.clone()) else { return };
        let Some(other) = self.all.iter().find(|i| i.address == a && i.view == now.view).map(|i| i.key.clone()) else { return };
        self.trade(&now.key, &other);
        self.refresh();
        self.arrange()
    }
    pub fn trade(&mut self, a: &str, b: &str) {
        for k in &mut self.order {
            if k == a { *k = b.into() } else if k == b { *k = a.into() }
        }
    }
    /// The windows key and R: turns the pages shown together; a page alone gets the last one under it.
    pub fn turn_key(&mut self) {
        let Some(now) = self.current().filter(Item::free) else { return };
        let Some(view) = now.view else {
            if let Some(m) = self.mate(&now) {
                self.settle_beside(&m, &now, Side::Up)
            }
            return;
        };
        let Some(side) = logic::side_of(&self.windows, view) else { return };
        let holder = logic::side_holder(&self.windows, view).map(|w| w.address.clone());
        if let Some(page) = self.group_of(&now).into_iter().find(|i| Some(&i.address) == holder.as_ref()) {
            let next = match side { Side::Left => Side::Up, Side::Up => Side::Left, Side::Right => Side::Down, Side::Down => Side::Right };
            self.settle(&page, next, None);
            if page.key != now.key {
                self.dispatch(vec![focus_call(&now.address)])
            }
        }
    }
    /// Show `item` with `target`, after it: on the right, or under it when `side` is up. A group keeps its way. The rest of their
    /// Chrome windows stays where it was.
    pub fn join(&mut self, target: &Item, item: &Item, side: Side) {
        if target.key == item.key || self.detaching.is_some() || self.full(target.view, Some(&item.key)) {
            return;
        }
        let (target, item) = (target.clone(), item.clone());
        self.own_window(&item.clone(), false, Box::new(move |s, b| {
            s.own_window(&target.clone(), false, Box::new(move |s, a| {
                let Some(view) = s.win_at(&a).map(|w| w.view).filter(|_| a != b) else { return };
                // The last of its group: nothing that is already on the screen changes its place in the list.
                let group: Vec<String> = s.all.iter().filter(|i| target.view.is_some() && i.view == target.view).map(|i| i.key.clone()).collect();
                let last = group.iter().chain([&target.key]).filter_map(|k| s.order.iter().position(|o| o == k)).max().map_or(0, |n| n + 1);
                s.order = logic::moved(&s.order, &item.key, last);
                s.put_in(&b, view);
                let few = group.iter().filter(|k| **k != item.key).count() < 2;
                let mut calls = vec![move_call(&b, &view.to_string(), true)];
                if few {
                    calls.push(layout_call(side));
                    s.turned.insert(view, false);
                }
                s.dispatch(calls);
                s.settled()
            }))
        }))
    }
    pub fn separate(&mut self, item: &Item) {
        if !valid(&item.address) {
            return;
        }
        self.put_in(&item.address, own_view(&item.address));
        self.dispatch(vec![move_call(&item.address, EMPTY, false)]);
        self.refresh()
    }
    pub fn split_toggle(&mut self) {
        let Some(now) = self.current().filter(|i| i.low == 0.0) else { return };
        // A floating page settles beside the page behind it.
        if now.hover {
            return self.float_back(&now, true, None);
        }
        if now.view.is_some() {
            let others: Vec<Item> = self.items.iter().filter(|i| i.view == now.view && i.key != now.key).cloned().collect();
            return others.iter().for_each(|i| self.separate(i));
        }
        if let Some(m) = self.mate(&now) {
            self.join(&now, &m, Side::Left)
        }
    }
    /// The page seen before this one. With everything in one Chrome window, the next page of the list.
    fn mate(&self, now: &Item) -> Option<Item> {
        let last = self.windows.iter().filter(|w| w.address != now.address && !w.floating && !self.full(Some(w.view), None)).min_by_key(|w| w.focus);
        last.and_then(|w| self.items.iter().find(|i| i.address == w.address && (!i.tab() || i.pane))).or_else(|| logic::neighbour(&self.pages(), &now.key, 1)).cloned()
    }
    pub fn new_pane(&mut self) {
        let now = self.back_item().filter(|i| !self.full(i.view, None));
        let Some(now) = now else { return self.send(json!({"op": "new_pane"})) };
        self.own_window(&now, false, Box::new(|s, a| {
            s.await_window(None, Box::new(move |s, b| {
                if let Some(view) = s.win_at(&a).map(|w| w.view) {
                    s.dispatch(vec![move_call(&b, &view.to_string(), true)])
                }
            }));
            s.send(json!({"op": "new_pane"}))
        }))
    }
    /// The compositor puts one page on the left and piles up the others: from four on, half of them go to the left.
    pub fn grid_fit(&mut self) {
        let c = logic::columns(&self.windows, &self.turned);
        let Some(view) = c.view else { return };
        let turned = self.turned.get(&view) == Some(&true);
        let text = format!("{view},{},{},{},{turned}", c.left.len(), c.right.len(), c.turn);
        let (change, turn, stacked) = (c.change, c.turn, c.stacked);
        let panes: Vec<(String, [f64; 2])> = c.left.iter().chain(&c.right).map(|w| (w.address.clone(), w.size)).collect();
        if self.detaching.is_some() || self.starting || !self.calm_yet() {
            return;
        }
        // Two left, or one: they are told from the first one again, in the order of the list.
        if turned && panes.len() < 3 {
            let k = stacked as usize;
            let share = if panes.len() < 2 { 0.0 } else { panes[0].1[k] / (panes[0].1[k] + panes[1].1[k]) };
            self.turned.insert(view, false);
            self.settling = now();
            let mut calls = vec![layout_call(if stacked { Side::Up } else { Side::Left })];
            if share > 0.0 {
                if self.all.iter().find(|i| i.view == Some(view)).map(|i| &i.address) != Some(&panes[1].0) {
                    calls.push(swap_call(&(panes[1].0.clone(), panes[0].0.clone())))
                }
                calls.push(share_call(share))
            }
            self.dispatch(calls);
            return self.settled();
        }
        if change == 0 || text == self.grid_tried {
            return;
        }
        self.grid_tried = text;
        self.clock.restart(T::GridAgain, 1500);
        if turn {
            self.turned.insert(view, false);
            self.dispatch(vec![layout_call(Side::Left)]);
            return self.settled();
        }
        self.dispatch(master_calls(change));
        self.clock.restart(T::Read, 4)
    }
    /// The screen follows the list: its pages from left to right, then from top to bottom.
    pub fn arrange(&mut self) {
        let c = logic::columns(&self.windows, &self.turned);
        let (view, change) = (c.view, c.change);
        if change != 0 || self.detaching.is_some() || self.starting || !self.held.is_empty() || !self.calm_yet() || view.is_none() {
            return;
        }
        let wanted: Vec<String> = self.all.iter().filter(|i| i.view == view && !i.address.is_empty()).map(|i| i.address.clone()).collect();
        let swaps = logic::exchanges(&self.windows, &wanted, &self.turned);
        let text = format!("{view:?}{swaps:?}");
        if swaps.is_empty() || text == self.grid_tried {
            return;
        }
        self.grid_tried = text;
        self.clock.restart(T::GridAgain, 1500);
        self.dispatch(swaps.iter().map(swap_call).collect());
        self.clock.restart(T::Read, 4)
    }

    // ---- Floating pages ------------------------------------------------------------------
    // One comes in front, and leaves (without closing) as soon as something behind it is chosen. Kept in front, it stays over every
    // page. Put away, it waits in a hidden view.
    pub fn screen(&self) -> crate::screen::wl::Screen {
        let all = self.wl.inner.screens();
        let on = |s: &&crate::screen::wl::Screen| self.focused().is_some_and(|w| w.at[0] >= s.x && w.at[0] < s.x + s.w && w.at[1] >= s.y && w.at[1] < s.y + s.h);
        all.iter().find(on).or(all.first()).cloned().unwrap_or(crate::screen::wl::Screen { w: 1280.0, h: 720.0, ..Default::default() })
    }
    pub fn room(&self) -> Area {
        let (s, n) = (self.screen(), self.geo.narrow);
        Area { x: s.x + n, y: s.y, w: s.w - n, h: s.h }
    }
    /// The page and its frame always stay on the screen: beside the bar by themselves, over it when they are put there.
    pub fn beside(&self) -> Area {
        framed(self.room())
    }
    fn whole(&self) -> Area {
        let s = self.screen();
        framed(Area { x: s.x, y: s.y, w: s.w, h: s.h })
    }
    fn set_over(&mut self, address: &str, view: i64) {
        if view != 0 { self.over_bar.insert(address.into(), view); } else { self.over_bar.remove(address); }
    }
    pub fn frames(&self) -> Vec<&Win> {
        let f = self.focused();
        if f.is_some_and(|f| f.full > 0) {
            return Vec::new();
        }
        self.windows.iter().filter(|c| c.hovering() && !c.away() && (c.pinned || f.is_some_and(|f| c.view == f.view))).collect()
    }
    pub fn frame_box(&self, w: &Win) -> Area {
        self.grab.as_ref().filter(|g| g.address == w.address).map_or(Area { x: w.at[0], y: w.at[1], w: w.size[0], h: w.size[1] }, |g| g.now)
    }
    /// The bar goes under the pages that float over it, except while it is being used.
    pub fn covered(&self) -> bool {
        let edge = self.screen().x + self.geo.wide;
        self.page.is_empty() && !self.editing && self.drag.is_none() && !self.sizing && self.frames().iter().any(|w| self.frame_box(w).x - RIM < edge)
    }
    /// box and kept: as remembered from the last session, then it starts put away.
    pub fn float_out(&mut self, item: &Item, at: Option<(f64, f64)>, own: Option<[f64; 4]>, kept: bool) {
        if item.low > 0.0 {
            let key = item.key.clone();
            let then: Option<Then> = at.map(|at| Box::new(move |b: &mut Bar| if let Some(i) = b.find(&key) { b.float_out(&i, Some(at), None, false) }) as Then);
            return self.low_end(item, then);
        }
        if item.hover || self.detaching.is_some() {
            return;
        }
        // What will be behind: the page on screen, or the previous one when that page itself comes out.
        let rest = item.view.and_then(|v| self.items.iter().find(|i| i.view == Some(v) && i.key != item.key).cloned());
        let behind = self.back_item().filter(|n| n.key != item.key).or(rest).or_else(|| self.last_item(&item.key)).or_else(|| self.pages().into_iter().find(|i| i.key != item.key).cloned());
        let key = item.key.clone();
        self.own_window(item, false, Box::new(move |s, a| {
            let b = logic::float_box(if own.is_some() { s.whole() } else { s.beside() }, at, own);
            let back = behind.and_then(|b| s.find(&b.key));
            let under = back.as_ref().and_then(|b| s.win_of(b)).map(|w| (w.view, w.view_name.clone()));
            s.clock.restart(T::FloatHold, 600);
            s.last_float = key;
            let mut calls = vec![tag(&a, "+hover"), float(&a, true), size_call(&a, b.w, b.h), at_call(&a, b.x, b.y)];
            let hidden = own.is_some() && !kept;
            if hidden {
                calls.push(move_call(&a, "\"special:hover\"", false))
            } else if let Some((view, _)) = &under {
                calls.extend([move_call(&a, &view.to_string(), true), focus_call(&a)]);
                if let Some(t) = back.as_ref().filter(|b| b.tab() && !b.pane) {
                    s.send(json!({"op": "activate_tab", "id": t.id, "quick": true}))
                }
            }
            if kept {
                calls.push(pin(&a, true))
            }
            s.dispatch(calls);
            s.change(&a, |w| {
                (w.tags, w.floating, w.pinned, w.at, w.size) = (vec!["hover".into()], true, kept, [b.x, b.y], [b.w, b.h]);
                if hidden { (w.view, w.view_name) = (-98, "special:hover".into()) } else if let Some(u) = under { (w.view, w.view_name) = u }
            });
            s.refresh()
        }))
    }
    /// Passwords, file choices, sign-in pages and video float by themselves: they join the others, at their own size. Each one
    /// once: the next reading of the windows may still be the one from before.
    pub fn welcome(&mut self) {
        let mut calls = Vec::new();
        let beside = self.beside();
        for n in 0..self.windows.len() {
            let w = &self.windows[n];
            if !logic::arrival(w) || !self.welcomed.insert(w.address.clone()) {
                continue;
            }
            let (a, b) = (w.address.clone(), logic::keep_inside(beside, w.at[0], w.at[1], w.size[0], w.size[1]));
            calls.extend([tag(&a, "+hover"), tag(&a, "+born")]);
            if [b.w, b.h] != w.size { calls.push(size_call(&a, b.w, b.h)) }
            if [b.x, b.y] != w.at { calls.push(at_call(&a, b.x, b.y)) }
            self.last_float = format!("w{a}");
            self.windows[n].tags.extend(["hover".into(), "born".into()])
        }
        if !calls.is_empty() {
            self.clock.restart(T::FloatHold, 600);
            self.dispatch(calls);
            self.refresh()
        }
        if !logic::popups(&self.popups, &self.windows, &self.map).is_empty() {
            self.clock.start(T::Strays, 80)
        }
    }
    /// The page may still change the name of its window: once it is quiet.
    pub fn strays(&mut self) {
        if !self.online {
            return;
        }
        let r = self.room();
        let b = logic::float_box(self.beside(), None, Some([r.x + (r.w - 540.0) / 2.0, r.y + (r.h - 680.0) / 2.0, 540.0, 680.0]));
        let all: Vec<String> = logic::popups(&self.popups, &self.windows, &self.map).iter().map(|w| w.address.clone()).collect();
        for a in all {
            let under = self.windows.iter().filter(|c| !c.floating && !c.away() && c.address != a && c.focus >= 0).min_by_key(|c| c.focus).map(|c| (c.view, c.view_name.clone()));
            self.welcomed.insert(a.clone());
            self.clock.restart(T::FloatHold, 600);
            self.last_float = format!("w{a}");
            let mut calls = vec![tag(&a, "+hover"), tag(&a, "+born"), client_call(&a, 0), float(&a, true), size_call(&a, b.w, b.h), at_call(&a, b.x, b.y)];
            calls.extend(under.as_ref().map(|u| move_call(&a, &u.0.to_string(), true)));
            calls.push(focus_call(&a));
            self.dispatch(calls);
            self.change(&a, |w| {
                (w.tags, w.floating, w.at, w.size) = (vec!["hover".into(), "born".into()], true, [b.x, b.y], [b.w, b.h]);
                if let Some(u) = under { (w.view, w.view_name) = u }
            });
            self.refresh()
        }
    }
    /// Never outside of the screen, nor by themselves over the bar: some programs (Windows ones above all) place themselves again
    /// after they have opened, and the bar may get wider. A program that insists is left alone after a few times.
    pub fn push_out(&mut self) {
        if self.grab.is_some() || self.sizing {
            return;
        }
        let (s, beside, whole, at) = (self.screen(), self.beside(), self.whole(), now());
        let mut calls = Vec::new();
        for w in &self.windows {
            // (the bar was restarted)
            if w.over() && !self.over_bar.contains_key(&w.address) && w.view > 0 {
                self.over_bar.insert(w.address.clone(), w.view);
            }
            if !w.hovering() || !w.mapped || w.full > 0 {
                continue;
            }
            let Some(b) = logic::aside(beside, s.x + s.w / 2.0, w.at, w.size, self.over_bar.contains_key(&w.address).then_some(whole)) else { continue };
            let p = self.pushed.entry(w.address.clone()).or_insert((at, 0));
            if at - p.0 >= 4000.0 {
                *p = (at, 0)
            }
            p.1 += 1;
            if p.1 > 8 {
                continue;
            }
            if [b.w, b.h] != w.size {
                calls.push(size_call(&w.address, b.w, b.h))
            }
            calls.push(at_call(&w.address, b.x, b.y))
        }
        if !calls.is_empty() {
            self.dispatch(calls);
            self.clock.restart(T::PushAgain, 250)
        }
    }
    /// Back in the list as a page of its own, or beside the page behind it.
    pub fn float_back(&mut self, item: &Item, beside: bool, side: Option<Side>) {
        if !valid(&item.address) {
            return;
        }
        let a = &item.address;
        let back = if beside { self.back_item().filter(|p| !self.full(p.view, Some(&item.key))) } else { None };
        let view = back.and_then(|b| self.win_of(&b).map(|w| w.view));
        let more = match (view, side) { (Some(v), Some(s)) => self.side_calls(v, item, a, s, Some(0.5)), _ => Vec::new() };
        self.clock.restart(T::FloatHold, 600);
        let mut calls = vec![pin(a, false), move_call(a, &view.map_or(EMPTY.into(), |v| v.to_string()), true), float(a, false), tag(a, "-hover"), tag(a, "-over"), focus_call(a)];
        calls.extend(more);
        self.dispatch(calls);
        self.set_over(a, 0);
        self.change(a, |w| (w.tags, w.floating, w.pinned) = (Vec::new(), false, false))
    }
    pub fn show_float(&mut self, item: &Item) {
        if !valid(&item.address) {
            return;
        }
        self.page = "";
        self.end_edit();
        // Without a known row, over whatever was last on screen.
        let view = if self.blank { None } else {
            self.back_item().and_then(|b| self.win_of(&b).map(|w| w.view)).or_else(|| self.windows.iter().filter(|c| !c.floating && c.focus >= 0).min_by_key(|c| c.focus).map(|c| c.view))
        };
        self.clock.restart(T::FloatHold, 600);
        self.last_float = item.key.clone();
        let a = &item.address;
        let mut calls = if item.kept { Vec::new() } else { vec![move_call(a, &view.map_or(EMPTY.into(), |v| v.to_string()), true)] };
        calls.extend([focus_call(a), "hl.dsp.window.bring_to_top()".into()]);
        if self.over_bar.contains_key(a) {
            calls.extend(over_calls(a, true));
            if let Some(v) = view { self.set_over(a, v) }
        }
        self.dispatch(calls);
        if item.tab() && !item.pane {
            self.send(json!({"op": "activate_tab", "id": item.id, "quick": true}))
        }
        // The one that was in front makes room.
        let away: Vec<String> = self.floats().iter().filter(|f| f.shown && !f.kept && f.address != *a).map(|f| f.address.clone()).collect();
        away.iter().filter(|a| valid(a)).for_each(|a| self.put_away(a))
    }
    pub fn toggle_float(&mut self) {
        let floats = self.floats();
        if let Some(a) = floats.iter().find(|i| i.active).or(floats.iter().find(|i| i.shown && !i.kept)).map(|i| i.address.clone()) {
            if valid(&a) { self.put_away(&a) }
            return;
        }
        match floats.iter().find(|i| i.key == self.last_float).or(floats.first()).map(|i| (*i).clone()) {
            Some(i) => self.show_float(&i),
            None => if let Some(now) = self.current() { self.float_out(&now, None, None, false) },
        }
    }
    /// Left in front unless something behind is really clicked, or another page is chosen in the bar: the focus alone may move with
    /// the pointer.
    pub fn settle_floats(&mut self) {
        if self.clock.on(T::FloatHold) || self.grab.is_some() {
            return;
        }
        let Some((a, name, floating, view)) = self.focused().map(|w| (w.address.clone(), w.view_name.clone(), w.floating, w.view)) else { return };
        // Reached without the bar (the keys, a program that calls): it was put away, it comes in front as from the list.
        if name == "special:hover" {
            if let Some(i) = self.floats().into_iter().find(|i| i.address == a).cloned() {
                self.show_float(&i)
            }
            return;
        }
        if !floating {
            let away: Vec<String> = self.windows.iter().filter(|c| c.hovering() && !c.fixed() && self.over_bar.get(&c.address).copied().unwrap_or(c.view) != view && !c.away()).map(|c| c.address.clone()).collect();
            away.iter().for_each(|a| self.put_away(a))
        }
    }
    pub fn put_away(&mut self, address: &str) {
        let pinned = self.win_at(address).is_some_and(|w| w.pinned);
        let calls = pinned.then(|| pin(address, false)).into_iter().chain([move_call(address, "\"special:hover\"", false)]).collect();
        self.dispatch(calls)
    }
    /// A press anywhere on the screen, told by the compositor.
    pub fn clicked(&mut self) {
        if self.menu.is_some() && self.over.on.is_none_or(|o| o.0 != "menu") {
            self.menu = None
        }
        let floats = |b: &Bar| b.windows.iter().filter(|c| c.hovering() && !c.away()).map(|c| (c.address.clone(), c.fixed())).collect::<Vec<_>>();
        let there = floats(self);
        if there.is_empty() {
            return;
        }
        self.clock.restart(T::PushAgain, 250);
        let front: Vec<String> = there.into_iter().filter(|w| !w.1).map(|w| w.0).collect();
        if !front.is_empty() && self.grab.is_none() {
            self.pointer(move |b, x, y| {
                if x < b.room().x || b.windows.iter().any(|c| c.floating && !c.away() && c.within(x, y, 10.0, HEAD + 2.0)) {
                    return;
                }
                front.iter().for_each(|a| b.put_away(a))
            })
        }
    }
    /// Moving and resizing: the pointer is read from the compositor, so that the page follows it exactly.
    pub fn pointer(&mut self, done: impl FnOnce(&mut Bar, f64, f64) + 'static) {
        self.hypr.ask("cursorpos", |b, text| {
            let p: Vec<f64> = text.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            if let [x, y] = p[..] { done(b, x, y) }
        })
    }
    pub fn grab_start(&mut self, address: Option<String>, mode: Corner) {
        self.pointer(move |b, x, y| {
            let under = |c: &&Win| c.hovering() && !c.away() && c.within(x, y, 0.0, 0.0);
            let w = match &address { Some(a) => b.win_at(a), None => b.windows.iter().filter(under).min_by_key(|c| c.focus) };
            let Some((a, at, size, focus)) = w.map(|w| (w.address.clone(), w.at, w.size, w.focus)) else { return };
            let from = Area { x: at[0], y: at[1], w: size[0], h: size[1] };
            b.grab = Some(Grab { address: a.clone(), mode, px: x, py: y, from, now: from });
            b.clock.restart(T::Grab, 8);
            if focus != 0 {
                b.dispatch(vec![focus_call(&a)])
            }
        })
    }
    pub fn grab_tick(&mut self) {
        if self.grab.is_none() {
            return;
        }
        self.clock.restart(T::Grab, 8);
        if !std::mem::replace(&mut self.grab_asked, true) {
            self.pointer(|b, x, y| {
                b.grab_asked = false;
                b.grab_step(x, y)
            })
        }
    }
    fn grab_step(&mut self, x: f64, y: f64) {
        let Some(g) = self.grab.clone() else { return };
        let (dx, dy, whole) = (x - g.px, y - g.py, self.whole());
        let b = if g.mode == Corner::Move { logic::keep_inside(whole, g.from.x + dx, g.from.y + dy, g.from.w, g.from.h) } else { logic::stretched(whole, g.from, g.mode, dx, dy) };
        if b == g.now {
            return;
        }
        let (a, over) = (g.address.clone(), b.x < self.beside().x);
        if let Some(view) = self.win_at(&a).filter(|w| !w.fixed()).map(|w| w.view).filter(|_| over != self.over_bar.contains_key(&a)) {
            self.set_over(&a, if over { view } else { 0 });
            self.dispatch(over_calls(&a, over));
            self.change(&a, |w| {
                w.pinned = over;
                w.tags.retain(|t| t.trim_end_matches('*') != "over");
                if over { w.tags.push("over".into()) }
            })
        }
        let mut calls = if (b.w, b.h) != (g.now.w, g.now.h) { vec![size_call(&a, b.w, b.h)] } else { Vec::new() };
        calls.push(at_call(&a, b.x, b.y));
        self.dispatch(calls);
        self.grab = Some(Grab { now: b, ..g })
    }
    pub fn grab_end(&mut self) {
        self.clock.stop(T::Grab);
        if let Some(g) = self.grab.take() {
            self.change(&g.address, |w| (w.at, w.size) = ([g.now.x, g.now.y], [g.now.w, g.now.h]));
            self.refresh();
            self.settled()
        }
    }

    // ---- Pages shown in the bar --------------------------------------------------------
    // A stack of rows like the list, and one page at a time under them; the others wait out of sight and go on playing. Any page or
    // window, and the real one: it is laid under a hole of the bar, below the titles, and stays on the screen whatever is open beside
    // the bar. The bar only decides where the hole is; what is inside belongs to the window.
    /// The page that is shown: the last one asked for; once it is gone, the one that took its place among the rows. After the bar
    /// alone was restarted, the one that is on the screen.
    pub fn low_front(&self) -> Option<Item> {
        let g = self.glued();
        let own = g.iter().find(|i| i.key == self.low_key);
        let pinned = || if self.low_key.is_empty() { g.iter().find(|i| self.win_of(i).is_some_and(|w| w.pinned)) } else { None };
        own.or_else(pinned).or(g.get(self.low_spot.min(g.len().saturating_sub(1)))).map(|i| (*i).clone())
    }
    /// Heights set by hand stay as long as the bar keeps its width. With another width a video or a game takes its shape again; an
    /// ordinary page keeps its height when there is room.
    fn low_hand(&self, l: &Low) -> bool {
        l.height > 1.0 && l.wide == self.geo.low_wide
    }
    fn bends(&self, i: &Item) -> bool {
        self.win_of(i).is_some_and(Win::bends)
    }
    fn low_shaped(&self, i: &Item) -> bool {
        self.lows.get(&i.key).is_some_and(|l| l.fill > 0.0) || !self.bends(i)
    }
    /// Ordinary pages share the height set by hand, so that the rows do not move from one to the other. What has a shape of its own
    /// keeps it.
    pub fn low_size(&mut self, height: f64) {
        let Some(front) = self.low_front() else { return };
        let keys: Vec<String> = if self.low_shaped(&front) { vec![front.key] } else { self.glued().iter().filter(|i| !self.low_shaped(i)).map(|i| i.key.clone()).collect() };
        let wide = self.geo.low_wide;
        for k in keys {
            if let Some(l) = self.lows.get_mut(&k) {
                (l.height, l.wide) = (height, wide)
            }
        }
    }
    /// What a page of the bar would like, the least it takes, and how firm it is about that. In points.
    pub fn low_own(&self, i: &Item, body: f64) -> (f64, f64, logic::Firm) {
        let floor = self.low_floor.get(&i.address).map_or(0.0, |f| f.1);
        let least = floor.max(60.0);
        let Some(l) = self.lows.get(&i.key).filter(|_| self.expanded && self.win_of(i).is_some_and(Win::docked)) else { return (0.0, least, logic::Firm::Loose) };
        let (hand, bends, wide) = (self.low_hand(l), self.bends(i), self.geo.low_wide);
        let want = if hand { l.height } else if l.fill > 0.0 { wide / l.fill } else if !bends { wide * l.shape } else if l.height > 1.0 { l.height } else { (body * 0.6).min(wide * l.shape) };
        (want.max(floor), least, if hand { logic::Firm::Hand } else if l.fill > 0.0 || !bends { logic::Firm::Shape } else { logic::Firm::Loose })
    }
    pub fn low_need(&self) -> f64 {
        self.low_front().and_then(|i| self.low_floor.get(&i.address).map(|f| f.0)).unwrap_or(0.0)
    }
    /// A Chrome window without tabs has nothing to hide: told that it is full screen, it would only show its warning and its round
    /// cross.
    fn dock(&mut self, a: &str) {
        self.low_placed.remove(a);
        let strip = self.win_at(a).is_some_and(|w| w.chrome() && !w.small());
        let mut calls = vec![tag(a, "+low"), float(a, true)];
        if strip { calls.push(strip_call(a)) }
        self.dispatch(calls);
        self.change(a, |w| (w.tags, w.floating, w.pinned) = (vec!["low".into()], true, false))
    }
    /// Where the window goes: a little larger than the hole when the zoom gives fractions, never smaller.
    fn low_box(&self, y: f64, h: f64) -> [i64; 4] {
        let s = self.screen();
        [s.x as i64, (s.y + y.floor()) as i64, self.geo.low_wide.ceil() as i64, ((y + h).ceil() - y.floor()) as i64]
    }
    pub fn low_place(&mut self) {
        self.measure();
        let f = self.focused().map(|f| (f.view, f.view_name.clone()));
        // A folded bar has no room for them, a full screen page no place: they wait out of sight, and go on playing.
        let hide = !self.expanded || self.windows.iter().any(|c| c.full > 1 && !c.docked() && f.as_ref().is_some_and(|f| c.view == f.0));
        let hidden = (-97, "special:low".to_string());
        let (mut calls, mut gone, mut after) = (Vec::new(), Vec::new(), Vec::new());
        let front = self.low_front().map(|i| i.key);
        for i in self.all.clone().iter().filter(|i| i.low > 0.0) {
            let Some(w) = self.win_of(i).filter(|w| w.docked()).cloned() else { continue };
            let (a, away) = (&w.address, w.away());
            let leave = [pin(a, false), move_call(a, "\"special:low\"", false)];
            if hide {
                if !away {
                    calls.extend(leave);
                    after.push((a.clone(), false, hidden.clone()))
                }
                continue;
            }
            let own = front.as_ref() == Some(&i.key);
            let spot = self.geo.spots.iter().find(|s| s.key == i.key).map(|s| (s.y, s.h));
            // One that waits is as large as if it were shown: nothing moves in it when it comes.
            let waits = || self.geo.spots.first().map(|s| (s, self.geo.low_plan.get(&i.key).copied().unwrap_or(0.0))).filter(|(_, h)| *h > 0.0 && !w.x11).map(|(s, h)| (s.y + s.h - h, h));
            let place = if own { spot } else if self.sizing || self.low_pulled { None } else { waits() };
            if let Some((y, h)) = place {
                let b = self.low_box(y, h);
                // (an old program follows the edge of the bar once it is let go: each new size makes it jump)
                if self.low_placed.get(a) != Some(&b) && !(w.x11 && (self.sizing || self.low_pulled)) {
                    if w.x11 {
                        self.low_asked.insert(a.clone(), now());
                        self.low_back.remove(a);
                        self.low_watch = 30;
                        self.clock.restart(T::LowWatch, 25)
                    }
                    calls.extend([size_call(a, b[2] as f64, b[3] as f64), at_call(a, b[0] as f64, b[1] as f64)]);
                    self.low_placed.insert(a.clone(), b);
                }
            }
            // The one that comes is on the screen before the other one leaves.
            if !own {
                if !away {
                    gone.extend(leave);
                    after.push((a.clone(), false, hidden.clone()))
                }
                continue;
            }
            if away || !w.pinned {
                calls.extend([move_call(a, "\"+0\"", false), pin(a, true)]);
                after.push((a.clone(), true, f.clone().filter(|_| away).unwrap_or((w.view, w.view_name.clone()))))
            }
        }
        calls.extend(gone);
        self.dispatch(calls);
        for (a, pinned, view) in after {
            self.change(&a, |w| (w.pinned, (w.view, w.view_name)) = (pinned, view))
        }
    }
    /// An old kind of window (X11, every Windows game) may answer a new size by moving itself, often to the middle of the screen, and
    /// nothing tells it: looked at for a moment after each size, then slowly, and put back. Some do not go under a size of their own,
    /// and take it back a moment later: they lead. It is learnt from what they do, for as long as they are in the bar.
    pub fn low_settle(&mut self) {
        if self.sizing || self.low_pulled {
            return;
        }
        let (at, mut calls) = (now(), Vec::new());
        for s in self.geo.spots.clone() {
            let b = self.low_box(s.y, s.h);
            let Some(w) = self.win_at(&s.address).filter(|w| w.x11 && w.pinned && self.low_placed.get(&w.address) == Some(&b)).cloned() else { continue };
            let more = [w.size[0] - b[2] as f64, w.size[1] - b[3] as f64];
            if more.iter().any(|m| *m > 1.0) && at - self.low_asked.get(&w.address).copied().unwrap_or(0.0) > 700.0 {
                let f = self.low_floor.entry(w.address.clone()).or_default();
                if more[0] > 1.0 { f.0 = w.size[0] + 1.0 }
                if more[1] > 1.0 { f.1 = w.size[1] }
                continue;
            }
            if (w.at[0] - b[0] as f64).abs() < 2.0 && (w.at[1] - b[1] as f64).abs() < 2.0 {
                continue;
            }
            // One that insists is left alone after a while.
            let t = self.low_back.entry(w.address.clone()).or_insert((0, 0.0));
            *t = (if at - t.1 > 5000.0 { 1 } else { t.0 + 1 }, at);
            if t.0 <= 10 {
                calls.push(at_call(&w.address, b[0] as f64, b[1] as f64))
            }
        }
        if !calls.is_empty() {
            self.dispatch(calls);
            self.low_watch = self.low_watch.max(12);
            self.clock.start(T::LowWatch, 25)
        }
    }
    pub fn low_look(&mut self) {
        for key in self.lows.keys().cloned().collect::<Vec<_>>() {
            let Some(i) = self.all.iter().find(|i| i.key == key && i.tab()) else { continue };
            let Some((id, window, fill)) = self.tabs.iter().find(|t| t.id == i.id).map(|t| (t.id, t.window, t.fill)) else { continue };
            let l = self.lows.get_mut(&key).unwrap();
            let fill = match fill { None => 0.0, Some(0.0) => l.fill, Some(f) => f };
            // (a video put in full screen, or another shape: its own height comes back)
            if fill != l.fill {
                l.fill = fill;
                if fill > 0.0 { l.height = 0.0 }
            }
            if self.online && self.asked_shape.insert(id, window) != Some(window) {
                self.send(json!({"op": "shape", "id": id}))
            }
        }
    }
    /// A game or a player of the system does not say its shape: it is read on the screen, from the black it leaves around its picture.
    /// (Without any black it says nothing: some fill whatever they are given.) Looked at once it is in place, and when it shows
    /// something else.
    fn low_unread(&self) -> Option<(String, String, String, [i64; 4])> {
        self.geo.spots.iter().filter(|s| s.from == s.y && s.to == s.y + s.h).find_map(|s| {
            let (b, w) = (self.low_box(s.y, s.h), self.win_at(&s.address)?);
            let there = (w.at[0] - b[0] as f64).abs() < 2.0 && (w.at[1] - b[1] as f64).abs() < 2.0 && (w.size[0] - b[2] as f64).abs() < 2.0;
            (!w.bends() && w.pinned && there && self.low_read.get(&w.address) != Some(&w.title)).then(|| (s.key.clone(), w.address.clone(), w.title.clone(), b))
        })
    }
    pub fn low_reads(&mut self) {
        if !self.low_reading && !self.sizing && self.low_unread().is_some() { self.clock.start(T::LowRead, 900) } else { self.clock.stop(T::LowRead) }
    }
    pub fn low_read_now(&mut self) {
        let Some((key, address, title, b)) = self.low_unread() else { return };
        self.low_reading = true;
        self.mail.job(move || crate::system::frame::run(&format!("{},{} {}x{}", b[0], b[1], b[2], b[3])), move |s: &mut Bar, said| {
            s.low_reading = false;
            s.low_read.insert(address, title);
            let (shape, own) = (said.ok().and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(0.0), b[2] as f64 / b[3] as f64);
            if let Some(l) = s.lows.get_mut(&key).filter(|_| shape > 0.1 && (shape - own).abs() > own * 0.02) {
                l.shape = 1.0 / shape
            }
        })
    }
    /// At the end of the stack, or before the one at `at`; -1: where the order of the rows has it. It is the one shown. height and
    /// wide: as it was set by hand, and the width of the bar then.
    pub fn low_put(&mut self, item: &Item, height: f64, at: i64, wide: f64) {
        if item.gap() || item.born || item.low > 0.0 || self.detaching.is_some() {
            return;
        }
        self.page = "";
        self.end_edit();
        let next = if at >= 0 { self.glued().get(at as usize).map(|i| i.key.clone()) } else { None };
        let behind = self.back_item().filter(|n| n.key != item.key).or_else(|| self.last_item(&item.key)).or_else(|| self.pages().into_iter().find(|i| i.key != item.key).cloned());
        let was = self.win_of(item).cloned();
        let bends = was.as_ref().is_some_and(Win::bends);
        let shape = match &was { Some(w) if !w.bends() => if w.floating { (w.size[1] / w.size[0].max(1.0)).clamp(0.2, 2.0) } else { 0.5625 }, _ => 0.75 };
        if item.tab() {
            self.low_tabs.insert(item.id);
        }
        let item = item.clone();
        self.own_window(&item.clone(), true, Box::new(move |s, a| {
            let (key, fresh) = (item.key.clone(), a != item.address);
            let others: Vec<Item> = s.glued().into_iter().filter(|i| i.key != key).cloned().collect();
            if let Some(last) = others.last().filter(|_| at != -1) {
                s.order.retain(|k| *k != key);
                let place = next.and_then(|n| s.order.iter().position(|k| *k == n)).or(s.order.iter().position(|k| *k == last.key).map(|n| n + 1)).unwrap_or(s.order.len());
                s.order.insert(place, key.clone())
            }
            let like = if height <= 1.0 && bends { others.iter().filter(|i| !s.low_shaped(i)).filter_map(|i| s.lows.get(&i.key)).find(|l| s.low_hand(l)).map(|l| l.height) } else { None };
            let tall = if height > 1.0 { height } else { like.unwrap_or(0.0) };
            let own = s.geo.low_wide;
            s.low_key = key.clone();
            s.lows.insert(key, Low { height: tall, wide: if tall == 0.0 { 0.0 } else if height > 1.0 && wide > 0.0 { wide } else { own }, shape, fill: 0.0 });
            s.clock.restart(T::LowHold, 600);
            if item.hover {
                s.dispatch(vec![pin(&a, false), tag(&a, "-hover")])
            }
            if !s.win_at(&a).is_some_and(Win::docked) {
                s.dock(&a)
            }
            s.refresh();
            s.low_place();
            s.low_look();
            if !item.shown && !fresh {
                return;
            }
            match behind.and_then(|b| s.find(&b.key)) {
                Some(back) => s.open(&back),
                None => {
                    s.blank = true;
                    s.dispatch(vec![empty_view()]);
                    s.refresh()
                }
            }
        }))
    }
    /// Back on the main part of the screen, an ordinary row again.
    pub fn low_end(&mut self, i: &Item, then: Option<Then>) {
        self.lows.remove(&i.key);
        self.clock.restart(T::LowHold, 600);
        self.low_floor.remove(&i.address);
        let key = i.key.clone();
        let done: Then = Box::new(move |s| {
            s.refresh();
            match then {
                Some(f) => f(s),
                None => if let Some(row) = s.find(&key) { s.open(&row) },
            }
        });
        if !self.win_of(i).is_some_and(Win::docked) {
            return done(self);
        }
        let a = &i.address;
        self.low_placed.remove(a);
        if let Some((id, window)) = self.tabs.iter().find(|t| i.tab() && t.id == i.id && t.popup).map(|t| (t.id, t.window)).filter(|_| self.online) {
            self.await_window(Some((id, window)), Box::new(move |s, _| done(s)));
            return self.send(json!({"op": "split_tab", "id": id}));
        }
        self.dispatch(vec![pin(a, false), move_call(a, EMPTY, true), float(a, false), tag(a, "-low")]);
        self.change(a, |w| (w.tags, w.floating, w.pinned, w.view, w.view_name) = (Vec::new(), false, false, own_view(a), String::new()));
        done(self)
    }
    pub fn low_toggle(&mut self) {
        match self.current() {
            Some(now) if now.low > 0.0 => self.low_end(&now, None),
            Some(now) => self.low_put(&now, 0.0, -2, 0.0),
            None => if let Some(first) = self.low_front() { self.open(&first) },
        }
    }
    pub fn low_follow(&mut self) {
        // While one is being put down, the windows are still those from before.
        if self.starting || self.detaching.is_some() || self.clock.on(T::LowHold) {
            return;
        }
        // Still laid in the bar by the compositor (the bar was restarted, or the page was not recognised at once): shown again.
        let back: Vec<Item> = self.all.iter().filter(|i| i.free() && !i.gap() && self.win_of(i).is_some_and(Win::docked)).cloned().collect();
        if !back.is_empty() {
            for i in back {
                let p = self.relow.iter().find(|r| r.key == i.key);
                let tall = p.map_or(0.0, |p| p.height).max(1.0);
                let wide = p.map(|p| p.wide).filter(|w| *w > 0.0).unwrap_or(self.geo.low_wide);
                let shape = if self.bends(&i) { 0.75 } else { 0.5625 };
                self.lows.insert(i.key, Low { height: if tall > 1.0 { tall } else { 0.0 }, wide: if tall > 1.0 { wide } else { 0.0 }, shape, fill: 0.0 });
            }
            return self.later("refresh", Bar::refresh);
        }
        for key in self.lows.keys().cloned().collect::<Vec<_>>() {
            let Some(i) = self.find(&key) else {
                if self.online || key.starts_with('w') {
                    self.lows.remove(&key);
                }
                continue;
            };
            if !valid(&i.address) {
                continue;
            }
            // Another page was opened in its window.
            if i.tab() && !i.pane {
                return self.low_end(&i, None);
            }
            if !self.win_of(&i).is_some_and(Win::docked) {
                self.dock(&i.address)
            }
        }
        // One that waited got the keyboard without the bar (a program that calls): it is the one to show.
        let called = self.focused().filter(|f| self.expanded && f.view_name == "special:low").and_then(|f| self.glued().into_iter().find(|i| i.address == f.address)).cloned();
        if let Some(c) = &called {
            self.low_key = c.key.clone();
            self.dispatch(vec!["hl.dsp.workspace.toggle_special(\"low\")".into()])
        }
        self.low_place();
        self.low_look();
        if let Some(c) = called {
            self.dispatch(vec![focus_call(&c.address)])
        }
    }

    // ---- Lines that are pulled -------------------------------------------------------------
    pub fn dividers(&self) -> Vec<Line> {
        logic::dividers(&self.windows, &self.turned)
    }
    pub fn resize_pane(&mut self, line: &Line, ratio: f64) {
        if line.key == "main" {
            return self.dispatch(vec![share_call(if line.flip { 1.0 - ratio } else { ratio })]);
        }
        // Relative steps from the last edge asked for, not from the last one read. The compositor counts them on the whole width of the
        // screen, the room of the bar included.
        let target = (line.from + ratio * line.size).round();
        let was = self.held_edges.get(&line.key).copied().unwrap_or(line.at);
        let scale = if line.vertical && !self.room_refused { (line.size + self.geo.narrow) / line.size } else { 1.0 };
        let step = ((target - line.at) * scale).round() - ((was - line.at) * scale).round();
        let by = if line.vertical { format!("x={step},y=0") } else { format!("x=0,y={step}") };
        self.dispatch(vec![format!("hl.dsp.window.resize({{{by},relative=true,{}}})", win(&line.address))]);
        self.held_edges.insert(line.key.clone(), target);
    }
    pub fn lines_take(&mut self, keys: &[String]) {
        self.held_lines = self.dividers();
        let lines: Vec<Line> = self.held_lines.iter().filter(|l| keys.contains(&l.key)).cloned().collect();
        self.held_edges = lines.iter().map(|l| (l.key.clone(), l.at)).collect();
        self.held = lines.into_iter().map(|l| Held { ratio: (l.at - l.from) / l.size, label: "", line: l }).collect()
    }
    pub fn lines_to(&mut self, x: f64, y: f64) {
        let mut change = false;
        for h in &mut self.held {
            let l = &h.line;
            let (ratio, label) = logic::snap((l.at + if l.vertical { x } else { y } - l.from) / l.size, l.size);
            change |= ratio != h.ratio;
            (h.ratio, h.label) = (ratio, label)
        }
        if change {
            self.clock.start(T::ResizeRate, 33)
        }
    }
    pub fn lines_apply(&mut self) {
        for h in self.held.clone() {
            self.resize_pane(&h.line, h.ratio)
        }
    }
    pub fn lines_end(&mut self) {
        if self.held.is_empty() {
            return;
        }
        if self.clock.on(T::ResizeRate) {
            self.clock.stop(T::ResizeRate);
            self.lines_apply()
        }
        self.held.clear();
        self.settled()
    }
    pub fn resize_step(&mut self, by: i64) {
        if let Some(l) = self.dividers().into_iter().find(|l| l.key == "main") {
            self.resize_pane(&l, logic::next_ratio((l.at - l.from) / l.size, by));
            self.settled()
        }
    }

    // ---- The width of the bar -----------------------------------------------------------------
    /// As wide as wanted while a page beside it keeps the 500 that Chrome needs. Pulled further than the middle of what is left, the
    /// bar takes the whole screen.
    pub fn bar_most(&self) -> f64 {
        (self.screen_wide() - 500.0).max(240.0)
    }
    pub fn screen_wide(&self) -> f64 {
        self.wl.inner.screens().first().map_or(1280.0, |s| s.w)
    }
    /// The whole screen: no page beside, no tab chosen in the list, only the stack of the bar. A tab that is opened, whoever opens it,
    /// brings the bar back to its width; so do its edge, the button and the key that folds it.
    fn fill(&mut self) {
        if self.filled {
            return;
        }
        if !self.cleared {
            self.filled_back = self.back_item().map_or(String::new(), |i| i.key)
        }
        self.filled = true;
        // (it will come back as wide as it was, not as it became on the way)
        if self.sizing { self.width = self.width_before } else { self.settle_fill() }
    }
    pub fn unfill(&mut self) {
        if std::mem::take(&mut self.filled) && !self.sizing {
            self.settle_fill()
        }
    }
    /// The pages are left, or come back, once the edge is let go: a change of page would take the pointer away from it.
    fn settle_fill(&mut self) {
        if self.filled == self.cleared {
            return;
        }
        self.cleared = self.filled;
        if !self.filled {
            if let Some(b) = self.find(&self.filled_back).filter(|i| i.low == 0.0).or_else(|| self.last_item("")) {
                self.open(&b)
            }
            return;
        }
        self.clock.restart(T::FillHold, 500);
        self.forget_draft();
        self.page = "";
        self.end_edit();
        let shown: Vec<String> = self.floats().iter().filter(|f| f.shown).map(|f| f.address.clone()).collect();
        shown.iter().for_each(|a| self.put_away(a));
        self.blank = true;
        let mut calls = vec![empty_view()];
        calls.extend(self.low_front().filter(|i| valid(&i.address)).map(|i| focus_call(&i.address)));
        self.dispatch(calls);
        self.refresh()
    }
    /// The room beside the bar: vanta_room() of our hyprland.lua gives it to the view on the screen only. A reserved area would change
    /// all pages at each step while the edge is pulled, hidden ones too. Without that function: a reserved area. One order at a time,
    /// the last width wins. A bar that grows is drawn first and covers the page for a picture or two; one that gets narrower lets the
    /// page come first: never a hole between the two.
    pub fn give_room(&mut self) {
        if now() - self.room_asked < 1500.0 {
            self.room_late = true;
            return;
        }
        (self.room_asked, self.room_given) = (now(), self.geo.narrow);
        let name = self.wl.inner.screens().first().map_or(String::new(), |s| s.name.clone());
        self.hypr.ask(&format!("eval vanta_room({}, \"{name}\")", self.geo.narrow.round()), |b, text| {
            b.room_asked = 0.0;
            b.room_refused = !text.starts_with("ok");
            if std::mem::take(&mut b.room_late) {
                b.give_room()
            }
        })
    }
    pub fn edge_take(&mut self) {
        (self.sizing, self.edge_wanted, self.width_before) = (true, self.geo.wide, self.width)
    }
    pub fn edge_to(&mut self, w: f64) {
        self.edge_wanted = w;
        self.clock.start(T::EdgeRate, 33)
    }
    pub fn edge_end(&mut self) {
        if !self.sizing {
            return;
        }
        self.clock.stop(T::EdgeRate);
        if (self.edge_wanted - self.geo.wide).abs() > 1.0 {
            self.size_bar(self.edge_wanted)
        }
        self.sizing = false;
        self.settle_fill();
        self.setting(json!({"op": "set_bar", "width": self.width as i64, "compact": !self.expanded}))
    }
    pub fn size_bar(&mut self, w: f64) {
        if self.expanded != (w >= 110.0) {
            self.page = "";
            self.end_edit();
            self.expanded = w >= 110.0
        }
        let most = self.bar_most();
        if w > (most + self.screen_wide()) / 2.0 {
            return self.fill();
        }
        self.unfill();
        if self.expanded {
            self.width = if (w - 240.0).abs() <= 12.0 { 240.0 } else { w.min(most).max(180.0).round() }
        }
    }
    pub fn toggle(&mut self) {
        if self.filled {
            return self.unfill();
        }
        self.expanded = !self.expanded;
        self.page = "";
        self.end_edit();
        self.setting(json!({"op": "set_bar", "compact": !self.expanded}))
    }
    /// The line above the stack of the bar, in the same way. `by`: how much higher.
    pub fn stack_take(&mut self) {
        let (Some(s), Some(front)) = (self.geo.spots.first().cloned(), self.low_front()) else { return };
        let least = self.low_floor.get(&front.address).map_or(0.0, |f| f.1).max(60.0);
        let rows = self.geo.list_lay.count.min(2) as f64 * self.geo.row as f64;
        self.stack_held = Some((s.h, least, ((self.geo.list.h as f64 - rows) / self.geo.scale).max(0.0)));
        self.low_pulled = true;
        self.low_size(s.h)
    }
    pub fn stack_to(&mut self, by: f64) {
        if let Some((own, least, most)) = self.stack_held {
            let by = by.min(most).max(least - own);
            self.low_size(own + (by * self.geo.scale).round() / self.geo.scale)
        }
    }
    pub fn stack_end(&mut self) {
        if self.stack_held.take().is_some() {
            self.low_pulled = false;
            self.clock.restart(T::InSight, 50);
            self.refresh()
        }
    }

    // ---- The empty windows of Chrome that wait out of sight, and the menus of old programs --------------
    /// They open out of sight from the start. Said again when the settings of the compositor are read again; a rule is compared with the
    /// whole title, which ends with the name of Chrome.
    pub fn spare_rule(&mut self) {
        self.hypr.ask("eval hl.window_rule({name=\"vanta-ready\", match={class=\"^google-chrome.*\", initial_title=\"^Vanta spare.*\"}, workspace=\"special:spare silent\", no_initial_focus=true}) hl.window_rule({name=\"vanta-air\", match={tag=\"air\"}, opacity=\"0.01 override 0.01 override 0.01 override\", no_focus=true, no_anim=true})", |_, _| {})
    }
    /// They are no pages (extension/worker.js). Once a page has moved in one it is one like any other, and comes to the screen as if it
    /// had just been opened.
    pub fn spare_out(&mut self, list: &mut Vec<Win>) {
        // (the one that was just given a page keeps this title until the page has come)
        // (floating or not: it floats while it is over the screen, in air())
        let empty = |w: &Win| w.browser() && w.title.starts_with("Vanta spare");
        if self.taken.as_ref().is_some_and(|a| !list.iter().any(|w| w.address == *a && empty(w))) {
            self.taken = None
        }
        let (idle, rest): (Vec<Win>, Vec<Win>) = list.drain(..).partition(|w| empty(w) && self.taken.as_ref() != Some(&w.address));
        *list = rest;
        // "ready": its page listens (spare.js); an extension of before 3.12 only knows how to move a page into it.
        let page = |w: &Win| w.title.strip_prefix("Vanta spare, ready").map(|t| t.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0));
        let away = |a: &String| idle.iter().any(|w| w.address == *a && w.view_name == "special:spare" && w.full_client == 2);
        // (this list may be from just before they were sent back: they are left alone until they are there)
        let done = !self.clock.on(T::Aired);
        let (back, out): (Vec<String>, Vec<String>) = std::mem::take(&mut self.airing).into_iter().filter(|a| idle.iter().any(|w| w.address == *a)).partition(|a| done && away(a));
        self.airing = out;
        self.aired.extend(back.into_iter().filter(|a| self.said.contains(a)).map(|a| (a, now())));
        // (one that was told again that it is full screen has everything to say again)
        self.aired.retain(|a, _| away(a));
        let idle: Vec<Win> = idle.into_iter().filter(|w| !self.airing.contains(&w.address)).collect();
        self.spares = idle.iter().filter(|w| w.view_name == "special:spare" && w.full_client == 2).filter_map(|w| Some((w.clone(), page(w)?))).collect();
        let mut calls: Vec<String> = idle.iter().filter(|w| w.view_name != "special:spare").map(|w| move_call(&w.address, "\"special:spare\"", false)).collect();
        // Full screen long before it is needed: what Chrome says about it is said to nobody.
        calls.extend(idle.iter().filter(|w| w.full_client != 2).map(|w| strip_call(&w.address)));
        // It opened on the screen all the same, before it had its title: what was there comes back.
        if idle.iter().any(|w| w.focus == 0 && w.view_name != "special:spare") {
            calls.push(match self.focused().map(|f| f.address.clone()) { Some(a) => focus_call(&a), None => empty_view() })
        }
        self.dispatch(calls);
        self.air()
    }
    /// Chrome writes "To exit full screen…" over every window that comes to the full screen, and only counts its 4 seconds from the moment
    /// they are drawn: over an empty window that nobody sees, they wait for the page. So each one is put over the screen for a moment,
    /// at 1 % of its colours: nothing is seen, the pointer and the keyboard go through it, and Chrome has said it.
    /// It would say it again a quarter of an hour later: before that, each has its turn again, one at a time so that the others can be taken.
    pub fn air(&mut self) {
        // (nothing is drawn over a game that has the whole screen)
        if !self.airing.is_empty() || self.focused().is_some_and(|w| w.full == 2) {
            return;
        }
        self.airing = self.spares.iter().map(|s| s.0.address.clone()).filter(|a| !self.aired.contains_key(a)).collect();
        if self.airing.is_empty() {
            let old = self.aired.iter().filter(|(a, _)| self.spares.iter().any(|s| s.0.address == **a)).min_by(|a, b| a.1.total_cmp(b.1));
            let Some(old) = old.filter(|(_, at)| now() - **at >= *HUSH * 0.9).map(|(a, _)| a.clone()) else { return };
            self.airing.push(old)
        }
        // Out of the full screen first: what Chrome wrote while it was hidden is drawn already, and it would wait for it for ever.
        let calls = self.airing.iter().flat_map(|a| [tag(a, "+air"), float(a, true), move_call(a, "\"+0\"", false), pin(a, true), client_call(a, 0)]).collect();
        self.spares.retain(|s| !self.airing.contains(&s.0.address));
        self.said.clear();
        self.dispatch(calls);
        self.clock.restart(T::Airing, 300);
        self.clock.restart(T::Aired, 7500)
    }
    pub fn air_full(&mut self) {
        // (the full screen takes the pin away; without it, they would stay with the page of now when another one is opened)
        self.dispatch(self.air_still())
    }
    /// When another page comes to the screen, they follow it and the compositor takes the full screen from them on the way: it is given
    /// back in the same go, so that Chrome sees nothing and its seconds go on.
    pub fn air_still(&self) -> Vec<String> {
        if self.airing.is_empty() || !self.clock.on(T::Aired) || self.clock.on(T::Airing) {
            return Vec::new();
        }
        self.airing.iter().flat_map(|a| [strip_call(a), pin(a, true)]).collect()
    }
    /// The page was changed by someone else than the bar: Chrome has seen it, and writes from the beginning.
    pub fn air_again(&mut self) {
        if !self.clock.on(T::Aired) || self.clock.on(T::Airing) {
            return;
        }
        self.hypr.ask("j/clients", |b, text| {
            let list: Vec<Win> = serde_json::from_str::<Vec<Value>>(text).unwrap_or_default().iter().map(Win::read).collect();
            if b.clock.on(T::Aired) && b.airing.iter().any(|a| list.iter().any(|w| w.address == *a && w.full_client != 2)) {
                b.clock.restart(T::Airing, 20);
                b.clock.restart(T::Aired, 7200)
            }
        })
    }
    /// Chrome leaves the full screen by itself when it could not write: such a window has its turn once more.
    pub fn air_end(&mut self) {
        self.hypr.ask("j/clients", |b, text| {
            let list: Vec<Win> = serde_json::from_str::<Vec<Value>>(text).unwrap_or_default().iter().map(Win::read).collect();
            b.said = b.airing.iter().filter(|a| list.iter().any(|w| w.address == **a && w.full_client == 2)).cloned().collect();
            // All in one picture: if Chrome saw that it leaves the full screen on the way, it would write once more.
            b.dispatch(b.airing.iter().flat_map(|a| [pin(a, false), move_call(a, "\"special:spare\"", false), float(a, false), strip_call(a), tag(a, "-air")]).collect());
            b.clock.restart(T::Read, 50)
        })
    }
    /// It is written again at the first key or move of the pointer after a quarter of an hour without any: over a film, or when a page
    /// comes back that nobody has seen for that long. So from time to time the pages are given a key that means nothing. (Measured: the
    /// pointer alone does not count, and any button takes the keyboard for good.)
    /// Those out of sight get the keyboard for that instant: not a conversation, which would believe that it is being read. And the page
    /// on the screen loses it: only when it has just changed (`moved`), under a film, or when it is not a page of Chrome; never in a game.
    pub fn hush(&mut self, moved: bool) {
        if self.needs() || self.grab.is_some() {
            return;
        }
        let t = now();
        self.hushed.retain(|a, _| self.windows.iter().any(|w| w.address == *a));
        let ages: Vec<(String, f64)> = self.windows.iter().filter(|w| w.chrome()).map(|w| (w.address.clone(), t - *self.hushed.entry(w.address.clone()).or_insert(t))).collect();
        let front = self.focused().map_or(String::new(), |w| w.address.clone());
        let film = self.items.iter().any(|i| i.address == front && i.sound.as_ref().is_some_and(|s| s.playing == Some(true)));
        let free = self.focused().is_none_or(|f| f.bends() && f.full != 2 && (moved || film || !f.chrome()));
        // Only the page in front of its window gets it. (One that is not known yet may be a conversation, one that sleeps would wake up.)
        let deaf = |a: &str| {
            let mut own = self.all.iter().filter(|i| i.address == a && i.pane).peekable();
            own.peek().is_some() && own.all(|i| !i.discarded && !logic::talks(&i.url, &i.title))
        };
        let (ahead, mut away): (Vec<_>, Vec<_>) = ages.into_iter().partition(|a| a.0 == front);
        away.retain(|a| free && a.1 >= *HUSH / 2.0 && deaf(&a.0));
        if !away.iter().any(|a| a.1 >= if moved { *HUSH / 2.0 } else { *HUSH * 1.2 }) {
            away.clear()
        }
        // The empty windows too, before their turn over the screen comes again: nothing in them minds.
        let spare = if moved { *HUSH / 2.0 } else { *HUSH * 0.8 };
        let empty: Vec<String> = self.spares.iter().map(|s| s.0.address.clone()).filter(|a| free && self.aired.get(a).is_some_and(|at| t - at >= spare)).collect();
        for a in &empty { self.aired.insert(a.clone(), t); }
        let due: Vec<String> = ahead.into_iter().filter(|a| a.1 >= *HUSH).chain(away).map(|a| a.0).collect();
        self.hushed.extend(due.iter().map(|a| (a.clone(), t)));
        let due: Vec<String> = due.into_iter().chain(empty).collect();
        if !due.is_empty() {
            self.dispatch(due.iter().map(|a| format!("hl.dsp.send_shortcut({{mods=\"\",key=\"F24\",{}}})", win(a))).collect())
        }
    }
    pub fn spare_taken(&mut self) {
        if self.detaching.is_some() {
            return;
        }
        if let Some(a) = self.windows.iter().find(|w| w.view_name == "special:spare" && self.taken.as_ref() != Some(&w.address)).map(|w| w.address.clone()) {
            self.dispatch(vec![move_call(&a, EMPTY, true), strip_call(&a), focus_call(&a)]);
            self.clock.restart(T::Read, 4)
        }
    }
    /// A Windows program draws its own menu, as a window: it is neither a page nor a floating one, and goes beside the bar.
    pub fn tray_menus(&mut self, list: &mut Vec<Win>) {
        self.menus.retain(|a| list.iter().any(|w| w.address == *a));
        let r = self.room();
        let fresh: Vec<String> = if now() - self.menu_due < 1500.0 { list.iter().filter(|w| w.x11 && !self.menus.contains(&w.address) && self.win_at(&w.address).is_none()).map(|w| w.address.clone()).collect() } else { Vec::new() };
        for a in fresh {
            self.menu_due = 0.0;
            self.dispatch(vec![at_call(&a, r.x, r.y)]);
            self.menus.insert(a);
        }
        list.retain(|w| !self.menus.contains(&w.address))
    }

    // ---- What can be done with a tab ---------------------------------------------------------
    /// The side a page has for itself, "" for one that shares its part with others.
    pub fn place_of(&self, i: &Item) -> &'static str {
        if i.low > 0.0 { return "bar" }
        if i.hover { return "float" }
        let Some(view) = i.view else { return "alone" };
        let group = self.group_of(i);
        // Two by two: the one at the top of its column has what this column gives.
        if group.len() > 3 {
            return group.iter().position(|o| o.key == i.key).and_then(|n| ["left", "right"].get(n).copied()).unwrap_or("");
        }
        let Some((side, w)) = logic::side_of(&self.windows, view).zip(logic::side_holder(&self.windows, view)) else { return "" };
        if w.address == i.address { side.name() } else if group.len() > 2 { "" } else if side == Side::Left { "right" } else if side == Side::Up { "down" } else { "" }
    }
    /// Those it is shown with, or would be: its group, otherwise what is on the screen. None for the page that is there alone.
    pub fn mates_of(&self, i: &Item) -> Vec<Item> {
        let b = if i.view.is_some() && i.free() { Some(i.clone()) } else { self.back_item() };
        b.map_or(Vec::new(), |b| self.group_of(&b)).into_iter().filter(|o| o.key != i.key).collect()
    }
    pub fn other_spaces(&self, i: &Item) -> Vec<Space> {
        self.spaces.iter().filter(|s| self.home_of.get(&i.key) != Some(&s.id)).cloned().collect()
    }
    pub fn put_at(&mut self, i: &Item, to: &'static str) {
        self.options.clear();
        let at = self.place_of(i);
        if to == at {
            return if to == "float" { self.show_float(i) } else { self.open(i) };
        }
        match (to, at) {
            ("float", _) => self.float_out(i, None, None, false),
            ("bar", _) => self.low_put(i, 0.0, -2, 0.0),
            ("alone", "bar") => self.low_end(i, None),
            ("alone", "float") => self.float_back(i, false, None),
            ("alone", _) => {
                self.separate(i);
                self.dispatch(vec![focus_call(&i.address)])
            }
            (_, "bar") => {
                let key = i.key.clone();
                self.low_end(i, Some(Box::new(move |s| if let Some(i) = s.find(&key) { s.put_at(&i, to) })))
            }
            (side, "float") => self.float_back(i, true, Side::read(side)),
            (side, _) => {
                let Some(side) = Side::read(side) else { return };
                if i.view.is_some() {
                    self.settle(i, side, Some(0.5))
                } else if let Some(m) = self.mates_of(i).first() {
                    self.settle_beside(&m.clone(), i, side)
                }
            }
        }
    }

    // ---- Dragging rows -----------------------------------------------------------------
    fn order_at(&self, index: usize) -> usize {
        let l = self.listed();
        let place = |k: &str| self.order.iter().position(|o| o == k);
        l.get(index).and_then(|i| place(&i.key)).or(l.last().and_then(|i| place(&i.key)).map(|n| n + 1)).unwrap_or(self.order.len())
    }
    /// x and y: pixels of the screen from the corner of the list.
    pub fn drag_move(&mut self, x: f64, y: f64, over_space: String) {
        let Some(drag) = self.drag.clone() else { return };
        self.drag_at = (x, y);
        self.over_space = over_space;
        self.measure();
        let g = &self.geo;
        let row = g.row as f64;
        self.over_low = self.drag_out.is_none() && self.over_space.is_empty() && y > g.list.h as f64;
        self.low_mark = None;
        if self.over_low {
            let glued = self.glued();
            let at = logic::under(&g.glue_lay, &glued, g.glue.w as f64, row, x, y - (g.glue.y - g.list.y) as f64 + self.glue_scroll);
            let mark = |k: &str, late: bool| { let r = &g.glue_lay.rows[k]; Mark { x: r.x, y: r.y + if late { row + r.extra } else { 0.0 } - 1.0, w: r.w, ..Mark::default() } };
            let late = at.is_some_and(|a| a.1 >= 0.5);
            let (index, m) = (at.map_or(glued.len(), |a| a.0 + late as usize), at.map(|a| mark(&glued[a.0].key, late)).or(glued.last().map(|l| mark(&l.key, true))));
            (self.low_index, self.low_mark) = (index, m)
        }
        if self.drag_out.is_some() || self.over_low {
            self.clock.stop(T::Hold);
            self.clock.stop(T::EdgeScroll);
            self.over_key.clear();
            self.merge_key.clear();
            return;
        }
        let listed: Vec<Item> = self.listed().into_iter().cloned().collect();
        let refs: Vec<&Item> = listed.iter().collect();
        let (inner, wide) = (y + self.scroll, g.list.w as f64);
        let at = logic::under(&g.list_lay, &refs, wide, row, x, inner);
        let over = at.map(|a| &listed[a.0]);
        let part = at.map_or(0.0, |a| a.1);
        self.drop_out = over.is_none_or(|o| o.view.is_none() || o.view != drag.view);
        // The edges of a row are the places before and after it.
        let inside = over.filter(|o| o.key != drag.key && o.free() && drag.free() && (0.2..=0.8).contains(&part) && (o.gap() || !self.full(o.view, Some(&drag.key))));
        match inside {
            Some(o) if o.gap() => {
                self.clock.stop(T::Hold);
                self.over_key.clear();
                self.merge_key = o.key.clone()
            }
            o => {
                let key = o.map_or("", |o| &o.key).to_string();
                if key != self.over_key || self.merge_key != key && !self.clock.on(T::Hold) {
                    if key.is_empty() { self.clock.stop(T::Hold) } else { self.clock.restart(T::Hold, 500) }
                    self.over_key = key;
                    self.merge_key.clear()
                }
            }
        }
        // Two columns: the place it takes. One column, or inside its own group: the line between two rows.
        let extra = |i: &Item| self.geo.list_lay.rows.get(&i.key).map_or(0.0, |r| r.extra);
        let last = listed.len().saturating_sub(1);
        if self.geo.broad && self.drop_out {
            let l = logic::landing(&refs, &drag.key, wide, row, &extra, x, inner);
            let gap = self.geo.gap as f64;
            (self.drop_index, self.drop_mark) = (l.index, Some(Mark { x: l.x, y: l.y, w: l.w - gap, h: row - gap, framed: true }))
        } else {
            self.drop_index = at.map_or(if y < 0.0 { 0 } else { listed.len() }, |a| a.0 + a.1.round() as usize);
            let near = at.or((!listed.is_empty()).then_some(if y < 0.0 { (0, 0.0) } else { (last, 1.0) }));
            self.drop_mark = near.map(|(n, part)| { let r = &self.geo.list_lay.rows[&listed[n].key]; Mark { x: r.x, y: (r.y + if part >= 0.5 { row + r.extra } else { 0.0 } - 1.0).max(0.0), w: r.w, h: 2.0, framed: false } })
        }
        let (tall, all) = (self.geo.list.h as f64, self.geo.list_lay.height);
        if (y < 20.0 && self.scroll > 0.0) || (y > tall - 20.0 && self.scroll < all - tall) { self.clock.start(T::EdgeScroll, 16) } else { self.clock.stop(T::EdgeScroll) }
    }
    pub fn edge_scroll(&mut self) {
        if self.drag.is_some() {
            self.scroll_to(self.scroll + if self.drag_at.1 < 20.0 { -6.0 } else { 6.0 });
            self.drag_move(self.drag_at.0, self.drag_at.1, self.over_space.clone())
        }
    }
    pub fn cancel_drag(&mut self) {
        (self.drag, self.drag_out, self.over_low, self.low_index, self.low_mark, self.drop_mark) = (None, None, false, 0, None, None);
        self.over_space.clear();
        self.over_key.clear();
        self.merge_key.clear();
        self.clock.stop(T::Hold);
        self.clock.stop(T::EdgeScroll)
    }
    pub fn drag_end(&mut self) {
        let Some(item) = self.drag.clone() else { return };
        let target = self.items.iter().find(|i| i.key == self.merge_key).cloned();
        let (index, to, out, down, below, leave) = (self.drop_index, self.over_space.clone(), self.drag_out, self.over_low, self.low_index, self.drop_out);
        let rows: Vec<Item> = self.listed().into_iter().cloned().collect();
        self.cancel_drag();
        let place = |s: &Bar, k: &str| s.order.iter().position(|o| o == k).unwrap_or(s.order.len());
        if down {
            if item.low == 0.0 {
                self.refresh();
                if let Some(i) = self.find(&item.key) { self.low_put(&i, 0.0, below as i64, 0.0) }
                return;
            }
            let glued: Vec<String> = self.glued().iter().map(|i| i.key.clone()).collect();
            let at = glued.get(below).map(|k| place(self, k)).or(glued.last().map(|k| place(self, k) + 1)).unwrap_or(self.order.len());
            self.order = logic::moved(&self.order, &item.key, at);
            return self.refresh();
        }
        if item.low > 0.0 && out.is_none() && to.is_empty() {
            self.order = logic::moved(&self.order, &item.key, self.order_at(index));
            return self.low_end(&item, None);
        }
        if out.is_some() {
            self.refresh();
            if let Some(i) = self.find(&item.key) { self.float_out(&i, out, None, false) }
            return;
        }
        if !to.is_empty() {
            if to == self.space {
                return self.refresh();
            }
            // Sent away: what was on the screen comes back.
            if let Some(b) = self.over.before.take() { self.open(&b) }
            if let Some(i) = self.find(&item.key) { self.move_to_space(&i, &to) }
            return;
        }
        if let Some(t) = target {
            if t.gap() {
                self.refresh();
                return self.place_at(t.place, Some(item));
            }
            // Already together: they exchange their places.
            if item.view.is_none() || item.view != t.view { self.join(&t, &item, Side::Left) } else { self.trade(&item.key, &t.key) }
            self.refresh();
            return self.arrange();
        }
        self.order = logic::moved(&self.order, &item.key, self.order_at(index));
        // Leaving a side-by-side block by dropping outside of it.
        if item.view.is_some() {
            let mut block = rows.iter().enumerate().filter(|(_, r)| r.view == item.view).map(|(n, _)| n);
            if let Some(first) = block.next() {
                if leave || index < first || index > block.last().unwrap_or(first) + 1 {
                    self.separate(&item)
                }
            }
        }
        self.tell_place(&item);
        self.refresh();
        self.arrange()
    }
}
