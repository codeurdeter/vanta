//! What is asked of the bar: by Chrome, by the keyboard, by what is typed in it.
use super::bar::*;
use super::find::{self, Action, App, Around, Choice, File, Hint, Past, Pick, Talk};
use super::logic::{self, Corner, Tab, Win};
use super::{jobs, pages::Clip, place::strip_call};
use serde_json::{json, Value};
use std::rc::Rc;

/// Every command of the bar once: all are found by name in the field, the usual ones are tiles of the settings. French words are
/// kept as search aliases. id, group, short name, name, words, sign, stops the computer.
type Told = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, bool);
const ACTIONS: [Told; 34] = [
    ("wifi", "link", "Wi-Fi", "Wi-Fi", "network internet reseau connexion", "wifi", false),
    ("hotspot", "link", "Hotspot", "Wi-Fi hotspot", "share connection partage partager connexion reseau point acces", "router", false),
    ("bluetooth", "link", "Bluetooth", "Bluetooth", "headphones device casque", "bluetooth", false),
    ("tailscale", "link", "Tailscale", "Tailscale", "vpn", "network", false),
    ("claude-rc", "link", "Claude", "Claude Remote", "remote control code mobile distance veille claude-rc", "code", false),
    ("phone", "link", "Phone", "Phone", "kde connect telephone portable mobile android ring sonner envoyer", "smartphone", false),
    ("sound", "", "", "Sound", "volume mixer applications output microphone son melangeur casque micro", "volume-2", false),
    ("mute", "", "", "Mute", "silence volume couper son muet", "volume-x", false),
    ("drive", "", "", "Google Drive", "files cloud fichiers", "cloud", false),
    ("area", "take", "Area", "Capture an area", "screenshot zone", "crop", false),
    ("screen", "take", "Screen", "Capture the screen", "screenshot ecran", "camera", false),
    ("text", "take", "Text", "Copy text from the screen", "ocr read image lire texte copier extraire", "scan-text", false),
    ("video", "take", "Record", "Record the screen", "video film", "video", false),
    ("lock", "power", "Lock", "Lock the screen", "verrouiller session", "lock", false),
    ("keys", "", "", "Keyboard shortcuts", "help raccourcis touches", "keyboard", false),
    ("clock", "", "", "Date and time", "clock seconds format heure horloge", "clock", false),
    ("low", "", "", "Show this page in the bar", "picture in picture pip mini video player small keep in sight bas image incrustation", "picture-in-picture-2", false),
    ("space", "", "", "New space", "group workspace espace groupe", "layers", false),
    ("restart-chrome", "", "", "Restart Chrome", "browser relaunch update redemarrer relancer navigateur chrome://restart", "rotate-cw", false),
    ("chrome-settings", "", "", "Chrome settings", "options preferences reglages parametres navigateur browser", "settings", false),
    ("chrome-sites", "", "", "Chrome site permissions", "options camera micro notifications pop-ups picture autorisations sites reglages", "settings", false),
    ("chrome-extensions", "", "", "Chrome extensions", "options add-ons modules", "puzzle", false),
    ("chrome-passwords", "", "", "Chrome passwords", "options mots de passe motdepasse", "key-round", false),
    ("chrome-downloads", "", "", "Chrome downloads", "telechargements fichiers", "download", false),
    ("chrome-history", "", "", "Chrome history", "historique", "history", false),
    ("gather", "", "", "Gather all tabs", "chrome window regrouper", "minimize-2", false),
    ("suspend", "power", "Sleep", "Sleep", "suspend veille", "bed", true),
    ("hibernate", "", "", "Hibernate", "hiberner", "snowflake", true),
    ("reboot", "power", "Restart", "Restart the computer", "reboot redemarrer", "rotate-cw", true),
    ("poweroff", "power", "Shut down", "Shut down the computer", "power off eteindre arreter", "power", true),
    ("battery", "", "", "Battery", "power charge batterie", "battery", false),
    ("keylight", "", "", "Keyboard light", "keys backlight clavier touches eclairage retroeclairage", "keyboard", false),
    ("clipboard", "", "", "Clipboard", "copy paste history presse papiers coller", "clipboard", false),
    ("reopen", "", "", "Reopen closed tab", "chrome undo rouvrir onglet annuler", "undo-2", false),
];
/// How long a page is out of sight before it goes behind another one, where Chrome can put it to sleep.
const LEFT: std::time::Duration = std::time::Duration::from_secs(600);
const PROPOSER: &str = "https://suggestqueries.google.com/complete/search?client=chrome&q=";

impl Bar {
    pub fn actions(&self) -> Vec<Action> {
        let own = |a: &&Told| self.personal || ["keys", "clock", "space", "gather", "reopen"].contains(&a.0);
        let mut out: Vec<Action> = ACTIONS.iter().filter(own).map(|a| Action { id: a.0.into(), group: a.1, tile: a.2, text: a.3.into(), words: a.4, glyph: a.5, on: false, power: a.6 }).collect();
        for a in &mut out {
            match &*a.id {
                "wifi" => a.on = self.status.0,
                "hotspot" => a.on = self.status.3,
                "tailscale" => a.on = self.status.1,
                "claude-rc" => a.on = self.status.4,
                "drive" => a.on = self.status.2 == Some(true),
                "keys" => a.on = self.page == "keys",
                "mute" if self.sounds.muted() => a.text = "Sound on".into(),
                "low" if self.current().is_some_and(|i| i.low > 0.0) => a.text = "Open this page large again".into(),
                "video" if self.recording.is_some() => (a.tile, a.text, a.glyph, a.on) = ("Stop", "Stop recording".into(), "square", true),
                _ => {}
            }
        }
        out.extend(self.spaces.iter().map(|s| Action { id: format!("space-{}", s.id), text: s.name.clone(), words: "space espace", glyph: "layers", ..Action::default() }));
        out
    }
    /// The panel leaves the picture before it is taken.
    pub fn act(&mut self, a: &Action) {
        if a.group == "take" || a.id == "lock" {
            self.leave_page()
        }
        if a.power {
            // Asks once more before the session stops.
            if self.pending_power == a.id {
                self.pending_power.clear();
                self.turn_off(&a.id)
            } else {
                self.pending_power = a.id.clone()
            }
            return;
        }
        match &*a.id {
            "wifi" => self.show("wifi"),
            "hotspot" => self.run(&["vanta-hotspot", "toggle"]),
            "bluetooth" => self.show("bluetooth"),
            "phone" => self.show("phone"),
            "sound" => self.show("sound"),
            "keys" => self.show("keys"),
            "clock" => self.show("clock"),
            "battery" => self.show("battery"),
            "clipboard" => self.show("clipboard"),
            "tailscale" => self.run(&["tailscale", if self.status.1 { "down" } else { "up" }]),
            "claude-rc" => {
                let stop = self.status.4;
                self.status.4 = !stop;
                self.mail.job(
                    move || jobs::said(&["systemctl", "--user", if stop { "stop" } else { "start" }, "claude-rc.service"]),
                    |b: &mut Bar, _| b.ask_status(),
                )
            }
            "mute" => self.sounds.mute_main(),
            "drive" => self.run(&["systemctl", "--user", "restart", "rclone-drive.service"]),
            "area" => self.run(&["vanta-shot", "area"]),
            "screen" => self.run(&["vanta-shot", "full"]),
            "text" => self.run(&["vanta-shot", "text"]),
            "video" => self.record(),
            "lock" => self.run(&["vanta-lock"]),
            "low" => self.low_toggle(),
            "space" => self.new_space(None),
            "restart-chrome" => self.restart_chrome(),
            "chrome-settings" => self.chrome_page("settings"),
            "chrome-sites" => self.chrome_page("settings/content"),
            "chrome-extensions" => self.chrome_page("extensions"),
            "chrome-passwords" => self.chrome_page("password-manager/passwords"),
            "chrome-downloads" => self.chrome_page("downloads"),
            "chrome-history" => self.chrome_page("history"),
            "gather" => self.send(json!({"op": "merge_panes"})),
            "keylight" => if let Some((v, max)) = self.key_light { self.set_key_light((v + 1) % (max + 1)) },
            "reopen" => self.undo_close(),
            id => if let Some(s) = id.strip_prefix("space-") { self.go_space(&s.to_string(), false) },
        }
    }
    fn record(&mut self) {
        if let Some(pid) = self.recording {
            return jobs::interrupt(pid);
        }
        if let Some(pid) = jobs::follow(&self.mail, &["vanta-record"], |b| b.recording = None) {
            self.recording = Some(pid)
        }
    }

    // ---- Chrome ------------------------------------------------------------------------
    /// What the bridge says: its tabs, and the settings.
    pub fn told(&mut self, s: Value) {
        let was = std::mem::replace(&mut self.online, s["online"] == true);
        let c = &s["settings"];
        if c.is_object() {
            let word = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
            let list = |k: &str| c[k].as_array().cloned().unwrap_or_default();
            self.old_pins = list("pins").iter().map(|p| (word(p, "id"), word(p, "url"), word(p, "name"))).collect();
            self.workspaces = list("workspaces").iter().map(|w| word(w, "name")).collect();
            if !self.sizing {
                self.width = c["width"].as_f64().unwrap_or(240.0)
            }
            self.used = c["used"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect();
            self.spaces = list("spaces").iter().map(|s| Space { id: word(s, "id"), name: word(s, "name") }).collect();
            if let Some(f) = c["clock"]["format"].as_str() {
                self.format = f.into()
            }
            if !std::mem::replace(&mut self.settings_loaded, true) {
                self.expanded = c["compact"] != true
            }
        }
        if let Some(id) = s["extension"].as_str() {
            logic::set_own(id)
        }
        let read = |k: &str| -> Vec<Tab> { s[k].as_array().into_iter().flatten().map(Tab::read).collect() };
        if was != self.online {
            self.online_changed()
        }
        (self.tabs, self.popups) = (Vec::new(), Vec::new());
        if self.online {
            self.tabs = read("tabs");
            for t in read("popups") {
                if self.low_mine(&t) { self.tabs.push(t) } else { self.popups.push(t) }
            }
        }
        self.refresh();
        self.low_look();
        self.ask_sounds();
        if !self.popups.is_empty() {
            self.welcome()
        }
        if !self.old_pins.is_empty() {
            self.clock.start(T::OldPins, 1500)
        }
    }
    /// Chrome refuses to be narrower than 500, except for its small windows without tabs: the page moves into one, as it is, and back
    /// into an ordinary window when it returns to the list. These are the ones we made.
    fn low_mine(&mut self, t: &Tab) -> bool {
        if self.low_tabs.contains(&t.id) {
            return true;
        }
        let ours = self.windows.iter().any(|w| w.small() && w.title == t.title) || self.waiting.iter().any(|r| r.low > 0.0 && !r.window && r.url == t.url);
        if ours {
            self.low_tabs.insert(t.id);
        }
        ours
    }
    pub fn send(&mut self, order: Value) {
        if !self.online {
            let url = order["url"].as_str().unwrap_or("").to_string();
            return self.start_chrome(&url);
        }
        self.setting(order)
    }
    pub fn setting(&mut self, order: Value) {
        if let Some(b) = &self.bridge {
            let op = order["op"].as_str().unwrap_or("").to_string();
            if !b.order(order) {
                eprintln!("order refused: {op}")
            }
        }
    }
    pub fn start_chrome(&mut self, url: &str) {
        match self.windows.iter().find(|w| w.chrome()).map(|w| w.address.clone()).filter(|_| url.is_empty()) {
            Some(a) => self.dispatch(vec![focus_call(&a)]),
            None => self.run(&[&*jobs::chrome(), url][..if url.is_empty() { 1 } else { 2 }]),
        }
    }
    /// A page alone in its view: new pages open in its window, so that nothing shown together is disturbed.
    fn home_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.pane && self.alone(t.id))
    }
    fn alone(&self, id: i64) -> bool {
        self.all.iter().any(|i| i.tab() && i.id == id && i.view.is_none() && i.free())
    }
    pub fn create_tab(&mut self, url: &str) {
        let window = self.active_tab().filter(|t| self.alone(t.id)).or(self.home_tab()).map(|t| t.window);
        let mut order = if self.online && !self.tabs.is_empty() && window.is_none() { json!({"op": "new_pane"}) } else { json!({"op": "create_tab"}) };
        if let Some(w) = window {
            order["windowId"] = w.into()
        }
        if !url.is_empty() {
            order["url"] = url.into()
        }
        self.send(order)
    }
    fn expect_new(&mut self) {
        if self.online {
            self.opening = Some(self.tabs.iter().map(|t| t.id).collect());
            self.clock.restart(T::OpeningEnd, 5000)
        }
    }
    /// A page in a new tab, named `said` in the list until it says its own title.
    pub fn fresh_page(&mut self, url: &str, said: &str) {
        let said = if said.is_empty() { "New tab" } else { said };
        self.opens(said);
        self.page = "";
        self.clicked_away = true;
        self.end_edit();
        self.clicked_away = false;
        self.expect_new();
        if !self.take_spare(url, said) {
            self.create_tab(url)
        }
    }
    /// The empty window that waits out of sight is on the screen in the same picture, and its page leaves at once: nothing has to be
    /// opened. First one where Chrome has already written what it always writes (air() in place.rs).
    fn take_spare(&mut self, url: &str, said: &str) -> bool {
        if !self.online || self.detaching.is_some() || find::web(url).is_none() {
            return false;
        }
        let Some(n) = self.spares.iter().position(|s| self.aired.contains_key(&s.0.address)).or((!self.spares.is_empty()).then_some(0)) else { return false };
        let (mut w, page) = self.spares.remove(n);
        let a = w.address.clone();
        // (its quarter of an hour began when Chrome wrote over it)
        if let Some(at) = self.aired.get(&a) { self.hushed.insert(a.clone(), *at); }
        self.dispatch(vec![move_call(&a, EMPTY, true), strip_call(&a), focus_call(&a)]);
        self.send(json!({"op": "take", "url": url, "title": said, "id": page}));
        self.windows_text.clear();
        self.windows.iter_mut().filter(|o| o.focus >= 0).for_each(|o| o.focus += 1);
        (w.view, w.view_name, w.focus) = (own_view(&a), String::new(), 0);
        self.windows.push(w);
        self.taken = Some(a);
        if !self.blank || self.gap_at.is_empty() { self.lay_draft(said) }
        self.refresh();
        self.clock.restart(T::Read, 4);
        true
    }
    pub fn type_address(&mut self) {
        self.editing = true;
        self.pages.focus_on("address", "", false);
        (self.listing, self.new_tab) = (false, true);
        self.query.clear();
        self.hold_keyboard()
    }
    pub fn hold_keyboard(&mut self) {
        self.taking = true;
        self.clock.restart(T::Taken, 150)
    }
    /// The bar hides the menu of Chrome: its own pages are commands here.
    fn chrome_page(&mut self, path: &str) {
        self.expect_new();
        self.create_tab(&format!("chrome://{path}"))
    }
    pub fn open_page(&mut self, url: &str) -> bool {
        if find::web(url).is_none() {
            return false;
        }
        if let Some(there) = self.all.iter().find(|i| i.tab() && find::same_page(&i.url, url)).cloned() {
            self.open(&there);
            return true;
        }
        self.fresh_page(url, &find::short_url(url));
        true
    }
    pub fn go_to(&mut self, url: &str, said: &str) {
        if url.trim_end_matches('/').eq_ignore_ascii_case("chrome://restart") {
            return self.restart_chrome();
        }
        // An empty new tab is used rather than opening a second one. The page that has the keyboard is always named: left alone, Chrome
        // takes its last window with tabs, never a page shown in the bar.
        if self.new_tab && !self.active_tab().is_some_and(|t| find::new_tab(&t.url)) {
            return self.fresh_page(url, said);
        }
        self.clicked_away = true;
        self.end_edit();
        self.clicked_away = false;
        self.tell_here(json!({"op": "navigate_active", "url": url}))
    }
    /// The page the buttons of the bar speak about, also when it is the one at the bottom.
    pub fn tell_here(&mut self, mut order: Value) {
        if let Some(id) = self.active_tab().map(|t| t.id) {
            order["id"] = id.into()
        }
        self.send(order)
    }
    /// Reload turns into a cross while the page loads, as in Chrome. It does so at once, before Chrome says so.
    pub fn loading(&self) -> bool {
        self.active_tab().is_some_and(|t| t.loading || self.clock.on(T::Reloading))
    }
    pub fn reload(&mut self) {
        if self.loading() {
            // Escape is Chrome's own key for this: the extension needs no right over the pages.
            self.clock.stop(T::Reloading);
            let at = self.all.iter().find(|i| i.active).and_then(|i| self.win_of(i)).filter(|w| w.chrome()).map(|w| w.address.clone());
            if let Some(a) = at {
                self.dispatch(vec![focus_call(&a), format!("hl.dsp.send_shortcut({{mods=\"\",key=\"Escape\",{}}})", win(&a))])
            }
            return;
        }
        self.clock.restart(T::Reloading, 400);
        self.tell_here(json!({"op": "reload"}))
    }
    /// Chrome stops as at the end of a session, then opens its pages again. Its rows wait for it, pins and places included.
    pub fn restart_chrome(&mut self) {
        if self.closing || self.starting {
            return;
        }
        self.page = "";
        self.end_edit();
        self.note();
        self.keep();
        self.closing = true;
        self.clock.restart(T::ClosingEnd, 60000);
        // The one whose windows are here, never another Chrome.
        let pid = self.windows.iter().find(|w| w.chrome()).map_or(0, |w| w.pid);
        self.mail.job(move || crate::start::stop(&pid.to_string()).is_ok(), |b: &mut Bar, ok| {
            b.closing = false;
            b.clock.stop(T::ClosingEnd);
            if ok {
                b.soon = true;
                if let Some(l) = &b.bridge { l.away() }
                b.clock.restart(T::ChromeStart, 300)
            }
        })
    }

    // ---- Address field -----------------------------------------------------------------
    /// Opening from the folded bar unfolds it only for the time of the choice.
    pub fn edit(&mut self, fresh: bool) {
        if !self.expanded {
            (self.expanded, self.fold_back) = (true, true)
        }
        let url = self.active_tab().map(|t| t.url.clone());
        self.page = "";
        self.naming = None;
        self.new_tab = fresh || url.is_none();
        self.listing = true;
        self.query.clear();
        self.editing = true;
        let text = if self.new_tab { String::new() } else { url.unwrap_or_default() };
        self.pages.focus_on("address", &text, true)
    }
    pub fn open_or_leave(&mut self) {
        if self.choosing() && self.listing { self.end_edit() } else { self.edit(true) }
    }
    pub fn end_edit(&mut self) {
        let typing = self.editing || self.paged;
        (self.editing, self.listing, self.talk_shown) = (false, false, false);
        self.query.clear();
        self.naming = None;
        self.pages.set("address", "");
        self.pages.blur();
        // A panel stays open, and keeps the keyboard.
        if !self.page.is_empty() {
            return;
        }
        self.paged = false;
        if std::mem::take(&mut self.fold_back) {
            self.expanded = false
        }
        // Give the keyboard back to the window that had it, unless another one just took it.
        if typing && !self.clicked_away {
            if let Some(a) = self.focused().map(|f| f.address.clone()) {
                self.dispatch(vec![focus_call(&a)])
            }
        }
    }
    pub fn choosing(&self) -> bool {
        self.editing && self.page.is_empty() && (!self.query.is_empty() || self.listing)
    }
    pub fn talking(&self) -> bool {
        self.choosing() && self.talk_shown && self.talk.is_some()
    }
    /// The letters changed: what can be found at once, then what needs a moment.
    pub fn query_changed(&mut self) {
        self.choice = 0;
        self.pending_power.clear();
        // Proposals that still go on with these letters stay where they are until the new ones come.
        let q = find::plain(&self.query);
        self.hints.retain(|h| find::plain(&h.text).starts_with(&q));
        self.hints.truncate(3);
        if self.query.chars().count() < 2 {
            self.files.clear();
            self.hints.clear()
        } else if self.choosing() {
            self.clock.restart(T::FileWait, 90);
            if self.personal {
                self.clock.restart(T::Propose, 70)
            }
        }
    }
    pub fn choosing_changed(&mut self) {
        // With the address of the page in the field, nothing is marked: Enter keeps that address.
        self.choice = if self.new_tab { 0 } else { -1 };
        if !self.choosing() {
            self.files.clear();
            self.hints.clear();
            self.choices.clear();
            self.choices_of.clear();
            return;
        }
        self.read_lists()
    }
    /// All that can be found by its name, read again each time the list opens.
    pub fn read_lists(&mut self) {
        self.mail.job(super::apps::list, |b: &mut Bar, all| b.apps = Rc::new(all));
        // Projects are listed once when the list opens, files are looked up as the name is typed.
        self.mail.job(|| crate::system::files::run("projects", "", "").unwrap_or_default(), |b: &mut Bar, t| b.projects = files(&t));
        // Visited pages are read from Chrome's own file each time the list opens, and searched here.
        if self.personal {
            self.mail.job(crate::chrome::history::run, |b: &mut Bar, t| if let Ok(v) = serde_json::from_str(&t) { b.past = Past::read(&v) })
        }
    }
    pub fn make_choices(&mut self) {
        if !self.choosing() {
            return;
        }
        let mut apps: Vec<App> = self.apps.iter().filter(|a| a.id != "footclient" && a.id != "foot-server").cloned().collect();
        apps.iter_mut().filter(|a| a.id == "foot").for_each(|a| a.name = "Terminal".into());
        find::by_use(&mut apps, &self.used, &self.usual);
        let files: Vec<File> = if self.query.is_empty() { Vec::new() } else { self.projects.iter().chain(self.files.iter().filter(|f| !self.projects.iter().any(|p| p.path == f.path))).cloned().collect() };
        let actions = self.actions();
        let marked = self.choices.get(self.choice as usize).map(|c| c.key.clone());
        let talk = self.talk.as_ref().and_then(|t| t.turns.last()).map_or(String::new(), |t| t.0.clone());
        let next = find::choices(&self.query, &Around { items: &self.all, apps: &apps, used: &self.used, habits: &self.habits, now: now(), actions: &actions, files: &files, past: &self.past, hints: &self.hints, ask: self.personal, talk: &talk });
        // For the same letters nothing moves any more: what was first stays first, and the marked row stays the marked one.
        if self.choices_of == self.query && !self.query.is_empty() && !self.choices.is_empty() {
            self.choices = find::settled(&self.choices, next);
            if let Some(n) = marked.and_then(|k| self.choices.iter().position(|c| c.key == k)) { self.choice = n as i64 }
        } else {
            self.choices = next;
            self.choices_of = self.query.clone()
        }
        self.choice = self.choice.min(self.choices.len() as i64 - 1)
    }
    /// What is typed is sent to Google for its proposals, as Chrome does; not sums, addresses or file names.
    pub fn propose(&mut self) {
        let q = self.query.clone();
        let n = q.chars().count();
        if !self.choosing() || !(2..=100).contains(&n) || q.starts_with(['~', '/']) || q.contains("://") || find::sum(&q).is_some() || !find::to_url(&q).starts_with("https://www.google.com/search?q=") {
            return self.hints.clear();
        }
        let url = format!("{}{}", crate::env("VANTA_SUGGEST_URL").unwrap_or_else(|| PROPOSER.into()), find::encoded(&q));
        self.mail.job(move || jobs::fetch(&url), move |b: &mut Bar, text| if b.choosing() && b.query == q {
            let fresh = text.map_or(Vec::<Hint>::new(), |t| find::hints(&t));
            fresh.into_iter().for_each(|h| if b.hints.iter().all(|o| o.text != h.text) { b.hints.push(h) })
        })
    }
    pub fn find_files(&mut self) {
        if self.files_busy {
            return;
        }
        self.files_busy = true;
        let q = self.query.clone();
        let words = q.clone();
        self.mail.job(move || crate::system::files::run("find", &words, "").unwrap_or_default(), move |b: &mut Bar, text| {
            b.files_busy = false;
            if b.query == q {
                b.files = files(&text)
            } else if b.query.chars().count() > 1 && b.choosing() {
                b.clock.restart(T::FileWait, 90)
            }
        })
    }
    pub fn submit(&mut self) {
        let text = self.pages.text("address").to_string();
        if self.talking() {
            return self.ask_claude(text.trim());
        }
        // Enter right behind the last letter: the choices on the screen are still those of the letters before.
        if self.choosing() && self.choices_of != self.query {
            self.choice = 0;
            self.make_choices()
        }
        match self.choices.get(self.choice as usize).filter(|_| self.choosing()).cloned() {
            Some(c) => self.choose(&c),
            None if self.new_tab && text.trim().is_empty() => {}
            None => self.go_to(&find::to_url(&text), text.trim()),
        }
    }
    pub fn habits_file(&self) -> std::path::PathBuf {
        self.memory.with_file_name("choices.json")
    }
    /// What is chosen for these letters comes higher the next time. A search is only kept when it was preferred to something else: the
    /// others stay out of that file.
    fn learn(&mut self, c: &Choice) {
        let Some(what) = find::habit(c).filter(|_| !self.query.is_empty() && self.choosing()) else { return };
        if what == super::guess::SEARCHED && self.choices.first().is_some_and(|f| f.key == c.key) && !self.habits.knows(&self.query) {
            return;
        }
        self.habits.learn(&self.query, &what, now());
        jobs::replace(&self.habits_file(), self.habits.write().as_bytes())
    }
    pub fn choose(&mut self, c: &Choice) {
        self.learn(c);
        match &c.pick {
            Pick::App(a) => self.launch(a),
            Pick::Ask(q) => self.ask_claude(q),
            Pick::Talk => self.talk_shown = true,
            Pick::Open(i) => {
                let empty = self.active_tab().filter(|t| self.new_tab && t.id != i.id && find::new_tab(&t.url)).map(|t| t.id);
                self.open(i);
                if let Some(id) = empty { self.send(json!({"op": "close_tab", "id": id})) }
            }
            Pick::Web { url, main, .. } => {
                let said = if *main { self.pages.text("address").trim().to_string() } else { c.text.clone() };
                self.go_to(url, &said)
            }
            // Turning off asks once more and stays in the list meanwhile.
            Pick::Do(a) if a.power && self.pending_power != a.id => self.pending_power = a.id.clone(),
            Pick::Do(a) => {
                // (the pages of Chrome open in the new tab; any other command speaks about the page of before)
                if a.id.starts_with("chrome-") { self.opens(&a.text) } else { self.drop_draft() }
                self.end_edit();
                if a.power { self.turn_off(&a.id) } else { self.act(a) }
            }
            Pick::File(f) => {
                self.opens(&f.name);
                self.end_edit();
                self.run(&[&*self.me(), "files", "open", &f.path, if f.project { "project" } else { "file" }])
            }
            Pick::Sum => {
                self.end_edit();
                self.run(&["wl-copy", "--", &c.value])
            }
            Pick::New => self.new_page(),
        }
    }

    // ---- Claude: a question typed in the field, answered under it -------------------------
    /// The last conversation stays at hand in the list until the next one.
    pub fn ask_claude(&mut self, question: &str) {
        if question.is_empty() || self.asking {
            return;
        }
        let old = self.talk.take().filter(|t| self.talk_shown && !t.id.is_empty() && !t.failed);
        let (id, mut turns) = old.map_or((String::new(), Vec::new()), |t| (t.id, t.turns));
        turns.push((question.into(), String::new()));
        self.talk = Some(Talk { id: id.clone(), busy: true, failed: false, doing: "…".into(), turns });
        (self.talk_shown, self.listing, self.asking) = (true, true, true);
        self.query.clear();
        self.pages.set("address", "");
        let mut command = vec![self.me(), "ask".into(), "new".into()];
        if !id.is_empty() {
            command.push(id)
        }
        jobs::talk(&self.mail, command, format!("{question}\n"), |b, line| if let Some(t) = &mut b.talk { t.hear(&line) }, |b| {
            b.asking = false;
            if let Some(t) = b.talk.as_mut().filter(|t| t.busy) {
                (t.busy, t.failed) = (false, true);
                if let Some(last) = t.turns.last_mut().filter(|l| l.1.is_empty()) {
                    last.1 = "Claude did not answer. Check the connection, or open a terminal and type: claude".into()
                }
            }
        })
    }
    pub fn talk_on(&mut self) {
        let Some(id) = self.talk.as_ref().map(|t| t.id.clone()) else { return };
        self.opens("Claude");
        self.end_edit();
        self.terminal(&[self.me(), "ask".into(), "resume".into(), id])
    }

    // ---- Panels: one at a time, opening under the first lines, over the tabs, which do not move -
    pub fn show(&mut self, name: &'static str) {
        if self.page == name {
            return self.leave_page();
        }
        self.drop_draft();
        let fold = !self.expanded || self.fold_back;
        self.came_from = if self.page == "settings" { "settings" } else { "" };
        (self.expanded, self.page) = (true, name);
        self.end_edit();
        self.fold_back = fold;
        self.pages.open(name);
        self.page_opened()
    }
    /// Left by its cross, Escape, its icon again, or a click anywhere else.
    pub fn leave_page(&mut self) {
        self.page = "";
        self.end_edit()
    }
    /// Something else was chosen: the keyboard already is where it belongs.
    pub fn drop_page(&mut self) {
        self.clicked_away = true;
        self.leave_page();
        self.clicked_away = false
    }

    // ---- Clipboard: Super+V lists what was copied; choosing pastes it ---------------------
    pub fn clip_read(&mut self, v: &Value) {
        let gone = v["forget"].as_str().or(v["id"].as_str()).unwrap_or("").to_string();
        self.clips.retain(|c| c.id != gone);
        if v["forget"].is_null() {
            self.clips.insert(0, Clip::read(v))
        }
    }
    pub fn clip_paste(&mut self, id: &str) {
        let (address, terminal) = self.focused().map_or((String::new(), false), |w| (w.address.clone(), ["foot", "kitty", "alacritty"].iter().any(|n| w.class.to_lowercase().starts_with(n))));
        self.leave_page();
        self.run(&[&*self.me(), "clip", "paste", id, if terminal { "CTRL SHIFT" } else { "CTRL" }, &address])
    }
    pub fn clip_forget(&mut self, id: &str) {
        self.clips.retain(|c| c.id != id);
        self.run(&[&*self.me(), "clip", "forget", id])
    }

    // ---- What plays, row by row: its controls unfold right under it ------------------------
    pub fn deck(&mut self, key: &str) {
        let on = !self.decks.remove(key);
        if on {
            self.decks.insert(key.into());
            if let Some(id) = self.find(key).filter(|i| i.tab() && self.online).map(|i| i.id) {
                self.send(json!({"op": "sound", "id": id}))
            }
        }
        self.refresh()
    }
    /// A page that starts to be heard is asked once for its player; the extension then tells every change.
    fn ask_sounds(&mut self) {
        let fresh: Vec<(i64, String)> = self.tabs.iter().filter(|t| t.audible && t.sound.is_none() && self.asked_sound.get(&t.id) != Some(&t.url)).map(|t| (t.id, t.url.clone())).collect();
        for (id, url) in fresh {
            self.asked_sound.insert(id, url);
            self.send(json!({"op": "sound", "id": id}))
        }
    }
    /// `what`: volume, mute, time, play or step. While a strip is dragged, only the last value counts: one at a time, the next one
    /// 40 ms later.
    pub fn set_sound(&mut self, tab: i64, what: Value) {
        let at = now();
        if let Some(s) = self.tabs.iter_mut().find(|t| t.id == tab).and_then(|t| t.sound.as_mut()) {
            if let Some(v) = what["volume"].as_f64() {
                s.volume = v;
                if v > 0.0 { s.muted = false }
            }
            if let Some(m) = what["mute"].as_bool() {
                s.muted = m
            }
            if s.at > 0.0 {
                s.time = what["time"].as_f64().unwrap_or(if s.playing == Some(true) { s.time + (at - s.at) / 1000.0 * s.rate } else { s.time });
                s.at = at
            }
            if let Some(p) = what["play"].as_bool() {
                s.playing = Some(p)
            }
            self.refresh()
        }
        if self.sound_next.as_ref().is_some_and(|n| n["id"] != tab) {
            self.send_sound();
        }
        let next = self.sound_next.get_or_insert_with(|| json!({"op": "sound", "id": tab}));
        for (k, v) in what.as_object().into_iter().flatten() {
            next[k] = v.clone()
        }
        if !self.clock.on(T::SoundNext) {
            self.clock.restart(T::SoundNext, 40);
            self.send_sound();
        }
    }
    pub fn send_sound(&mut self) -> bool {
        let next = self.sound_next.take();
        let some = next.is_some();
        if let Some(s) = next.filter(|_| self.online) {
            self.send(s)
        }
        some
    }

    // ---- Sound and light ---------------------------------------------------------------
    /// "light" or "sound", for a moment after their keys.
    fn flash(&mut self, which: &'static str) {
        self.flashed = which;
        self.clock.restart(T::FlashEnd, 1200)
    }
    pub fn set_light(&mut self, v: f64) {
        let v = v.round() as i64;
        self.light = Some(v);
        let _ = self.lamps.send(crate::system::machine::Lit::Screen(v));
    }
    /// Keys of the keyboard: the same steps as the wheel, down to 1 %, then silence.
    pub fn nudge_light(&mut self, up: bool) {
        if let Some(v) = self.light {
            self.set_light(logic::stepped(v as f64, up, 5.0).clamp(1.0, 100.0))
        }
        self.flash("light")
    }
    pub fn nudge_sound(&mut self, up: bool) {
        self.flash("sound");
        let Some((volume, muted)) = self.sounds.main() else { return };
        let v = (volume * 100.0).round();
        if muted {
            if up { self.sounds.mute_main() }
        } else if !up && v <= 1.0 {
            self.sounds.mute_main()
        } else {
            self.sounds.set_main(logic::stepped(v, up, 5.0).clamp(1.0, 100.0) / 100.0)
        }
    }
    pub fn set_key_light(&mut self, v: i64) {
        if let Some(k) = &mut self.key_light {
            k.0 = v;
            let _ = self.lamps.send(crate::system::machine::Lit::Keys(v));
        }
    }
    pub fn night(&mut self, k: i64) {
        self.kelvin = k;
        if k == 6500 { self.run(&["hyprctl", "hyprsunset", "identity"]) } else { self.run(&["hyprctl", "hyprsunset", "temperature", &k.to_string()]) }
    }
    pub fn night_toggle(&mut self) {
        self.night(if self.kelvin == 6500 { 3000 } else { 6500 })
    }

    // ---- Power -------------------------------------------------------------------------
    /// The rows close one by one while the computer stops: what is remembered must not change any more.
    pub fn turn_off(&mut self, action: &str) {
        self.keep();
        if action == "reboot" || action == "poweroff" {
            self.closing = true;
            self.clock.restart(T::ClosingEnd, 60000)
        }
        if action == "hibernate" { self.run(&["vanta-hibernate"]) } else { self.run(&["systemctl", action]) }
    }
    pub fn watch_battery(&mut self) {
        let b = &self.battery;
        if !b.there {
            return;
        }
        let (charge, unplugged, left) = (b.charge(), b.unplugged, logic::duration(b.to_empty));
        let (warned, step) = logic::battery_step(charge, unplugged, self.warned);
        self.warned = warned;
        if !unplugged {
            return self.clock.stop(T::LastMinute);
        }
        let title = format!("Battery at {charge} %");
        if step == 15 {
            self.run(&["notify-send", "-a", "Battery", &title, &if left.is_empty() { left } else { format!("{left} left") }])
        } else if step != 0 {
            self.run(&["notify-send", "-a", "Battery", "-u", "critical", &title, "Everything is saved and the computer stops in one minute. Plug it in to go on."]);
            self.clock.restart(T::LastMinute, 60000)
        }
    }

    // ---- The compositor -----------------------------------------------------------------
    pub fn read_windows(&mut self) {
        self.hypr.ask("j/clients", |b, text| {
            if text == b.windows_text {
                if b.fit_late {
                    b.grid_fit();
                    b.arrange()
                }
                return b.low_settle();
            }
            let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text) else { return };
            let mut list: Vec<Win> = list.iter().map(Win::read).collect();
            b.spare_out(&mut list);
            b.tray_menus(&mut list);
            b.windows = list;
            b.windows_text = text.into();
            b.refresh();
            b.spare_taken();
            b.welcome();
            b.grid_fit();
            b.arrange();
            b.push_out();
            b.settle_floats();
            b.low_settle()
        })
    }
    pub fn heard_news(&mut self, message: &str) {
        let Some((name, rest)) = message.split_once(">>") else { return };
        match name {
            // Some programs animate their title all the time: titles alone are read four times a second.
            "windowtitlev2" => return self.clock.start(T::Titles, 250),
            "configreloaded" => {
                self.spare_rule();
                self.give_room()
            }
            "activewindowv2" => {
                let early = self.taken.as_ref().is_some_and(|a| a[2..] == *rest && !self.map.values().any(|m| m == a));
                if self.blank && !early && !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_hexdigit()) {
                    self.blank = false;
                    self.active_message.clear()
                }
                // A new title also repeats which window is active: only a real change counts.
                if rest == self.active_message {
                    return;
                }
                self.active_message = rest.into()
            }
            "workspacev2" => self.air_again(),
            "openwindow" | "closewindow" | "movewindowv2" | "fullscreen" | "changefloatingmode" => {}
            _ => return,
        }
        // They come in small bursts: one reading for each burst.
        self.clock.start(T::Read, 4)
    }

    // ---- Keyboard shortcuts (keys are set in hyprland.lua) -------------------------------
    pub fn shortcut(&mut self, name: &str, down: bool) {
        let numbered = |start: &str| name.strip_prefix(start).and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=9).contains(n));
        match (name, down) {
            ("hold", true) => {
                (self.held_since, self.numbers) = (now(), true);
                self.clock.restart(T::NumbersEnd, 10000)
            }
            ("hold", false) => {
                self.numbers = false;
                self.tab_end()
            }
            ("alt", false) => self.tab_end(),
            // The Windows key alone, told on release: a short press opens the list, holding it shows the row numbers.
            ("super", false) => {
                self.numbers = false;
                if now() - self.held_since < 300.0 { self.open_or_leave() }
            }
            ("floatmove" | "floatsize", false) => self.grab_end(),
            ("click", false) => if std::mem::take(&mut self.over.quick) { self.release(1) },
            (_, false) => {}
            ("open", _) => self.open_or_leave(),
            ("tab", _) => self.tab_step(1),
            ("tabback", _) => self.tab_step(-1),
            ("clipboard", _) => self.show("clipboard"),
            ("notes", _) => self.show("notes"),
            ("settings", _) => self.show("settings"),
            ("keys", _) => self.show("keys"),
            ("address", _) => self.edit(false),
            ("next", _) => self.step(1),
            ("previous", _) => self.step(-1),
            ("down", _) => self.shift(1),
            ("up", _) => self.shift(-1),
            ("wider", _) => self.resize_step(1),
            ("narrower", _) => self.resize_step(-1),
            ("split", _) => self.split_toggle(),
            ("turn", _) => self.turn_key(),
            ("swapleft", _) => self.exchange(-1),
            ("swapright", _) => self.exchange(1),
            ("pane", _) => self.new_pane(),
            ("merge", _) => self.send(json!({"op": "merge_panes"})),
            ("bar", _) => self.toggle(),
            ("night", _) => self.night_toggle(),
            ("undo", _) => self.undo_close(),
            ("click", _) => {
                self.over.clicked = now();
                self.clicked()
            }
            ("louder", _) => self.nudge_sound(true),
            ("quieter", _) => self.nudge_sound(false),
            ("brighter", _) => self.nudge_light(true),
            ("darker", _) => self.nudge_light(false),
            ("float", _) => self.toggle_float(),
            ("floatpage", _) => if let Some(i) = self.current() { if i.hover { self.float_back(&i, false, None) } else { self.float_out(&i, None, None, false) } },
            ("floatmove", _) => self.grab_start(None, Corner::Move),
            ("floatsize", _) => self.grab_start(None, Corner::RightBottom),
            ("low", _) => self.low_toggle(),
            ("spacenext", _) => self.next_space(1),
            ("spaceprevious", _) => self.next_space(-1),
            _ => {
                if let Some(n) = numbered("row") { self.go_place(n - 1) }
                if let Some(n) = numbered("place") { self.place_at(n - 1, None) }
            }
        }
    }
    pub fn shortcut_names() -> Vec<String> {
        let own = "open hold alt tab tabback super clipboard notes address next previous down up wider narrower split turn swapleft swapright pane merge bar night settings keys undo click louder quieter brighter darker float floatpage floatmove floatsize low spacenext spaceprevious";
        own.split(' ').map(str::to_string).chain((1..10).flat_map(|n| [format!("row{n}"), format!("place{n}")])).collect()
    }
    /// An order given by another program (`vanta …`).
    pub fn order(&mut self, word: &str, more: &str) -> bool {
        match word {
            "toggle" => self.toggle(),
            "url" => self.edit(false),
            "page" => return self.open_page(more),
            "search" => self.edit(true),
            "pane" => self.new_pane(),
            "split" => self.split_toggle(),
            "close" => self.close_current(),
            "merge" => self.send(json!({"op": "merge_panes"})),
            "night" => self.night_toggle(),
            "settings" => self.show("settings"),
            "keys" => self.show("keys"),
            _ => return false,
        }
        true
    }

    // ---- Moments that have come -----------------------------------------------------------
    pub fn time(&mut self, t: T) {
        match t {
            T::InSight => if self.drag.is_none() { let key = if self.options.is_empty() { self.active_row() } else { self.options.clone() }; self.reveal(&key) },
            T::Propose => self.propose(),
            T::FileWait => self.find_files(),
            T::DraftEnd => {
                // What was asked never came.
                self.taken = None;
                if self.editing { self.draft = self.draft.take().map(|_| String::new()) } else { self.drop_draft() }
                self.read_windows()
            }
            T::SpaceHold | T::LowHold | T::FillHold => self.refresh(),
            T::WalkEnd => self.walk = None,
            T::WalkShow => if let Some(w) = &mut self.walk { w.shown = true },
            T::OldPins => self.old_pin(),
            T::ClosedEnd => self.closed.clear(),
            T::UndoEnd => if !self.starting { self.waiting.clear() },
            T::Remember => self.keep(),
            T::StartEnd => self.started(),
            T::Reopen => self.reopen(),
            T::Calm => if self.starting && self.online && self.clock.on(T::StartEnd) { self.start_end(50) },
            T::Pairing => self.pairing(),
            T::OpeningEnd => self.opening = None,
            T::FlashEnd => self.flashed = "",
            T::DetachEnd => self.detaching = None,
            T::GridAgain => self.grid_tried.clear(),
            T::FloatHold => self.settle_floats(),
            T::PushAgain | T::Titles | T::Read => self.read_windows(),
            T::PushSoon => self.push_out(),
            T::Strays => self.strays(),
            T::Grab => self.grab_tick(),
            T::Follow => self.follow_far(),
            T::LowSoon => self.low_place(),
            T::LowWatch => {
                self.read_windows();
                self.low_watch = self.low_watch.saturating_sub(1);
                if self.low_watch > 0 { self.clock.restart(T::LowWatch, 25) }
            }
            T::LowRead => self.low_read_now(),
            T::Hold => self.merge_key = self.over_key.clone(),
            T::EdgeScroll => self.edge_scroll(),
            T::SoundNext => if self.send_sound() { self.clock.restart(T::SoundNext, 40) },
            T::Tuck => if let Some((id, window)) = self.unseen { self.send(json!({"op": "tuck", "id": id, "windowId": window})) },
            T::Left => {
                // One at a time: where the next one goes depends on it. One that Chrome refuses waits for its next turn.
                if let Some(l) = self.left.iter_mut().find(|l| l.1.elapsed() >= LEFT) {
                    l.1 = std::time::Instant::now();
                    let id = l.0;
                    if let Some(window) = self.all.iter().find(|i| i.tab() && i.id == id).and_then(|i| logic::behind(&self.all, i.window)) {
                        self.send(json!({"op": "tuck", "id": id, "windowId": window}))
                    }
                }
                self.left_next()
            }
            T::Stepping => self.stepped.clear(),
            T::NumbersEnd => self.numbers = false,
            T::RoomSoon => self.give_room(),
            T::EdgeRate => self.size_bar(self.edge_wanted),
            T::ResizeRate => self.lines_apply(),
            T::ClosingEnd => self.closing = false,
            T::ChromeStart => self.run(&[&*jobs::chrome(), "--restore-last-session"]),
            T::LastMinute => if self.battery.unplugged { self.run(&["vanta-hibernate", "--or-sleep"]) },
            T::Heart => {
                let heard = self.hypr.listen();
                self.clock.restart(T::Heart, if heard { 30000 } else { 3000 });
                self.read_windows();
                self.hush(false);
                if self.airing.is_empty() { self.air() } else if !self.clock.on(T::Aired) { self.air_end() }
                self.poll_terminal(false)
            }
            T::Airing => self.air_full(),
            T::Hush => self.hush(true),
            T::Aired => self.air_end(),
            T::Status => if self.page == "settings" { self.ask_status(); self.clock.restart(T::Status, 3000) },
            // The compositor does not announce resizes: read the result.
            T::Settled => {
                self.read_windows();
                self.settled_left = self.settled_left.saturating_sub(1);
                if self.settled_left > 0 { self.clock.restart(T::Settled, 80) }
            }
            T::Taken => self.taking = false,
            T::OptionsEnd => self.options.clear(),
            T::Reloading | T::Tick | T::DeckTick | T::Filling | T::Ages => {}
            T::Warm(n) => self.warm(n),
            T::DateRest => { let f = self.pages.text("date").to_string(); self.set_clock(&f) }
            T::SashRest => self.over.sash = true,
            T::Levels => self.levels_rest(),
            T::NoteLife(id) => self.settle_note(id),
            T::ZoomRest => self.zoom_apply(),
            T::PanelTick => self.panel_tick(),
        }
    }
    pub fn poll_terminal(&mut self, restart: bool) {
        self.mail.job(move || {
            if restart { jobs::said(&["systemctl", "--user", "restart", "foot-server.service"]); }
            jobs::said(&["systemctl", "--user", "is-active", "foot-server.service"]).trim() == "active"
        }, |b: &mut Bar, on| b.terminal_ready = on)
    }
    /// Wakes up when the page left for the longest time has to go behind another one.
    pub fn left_next(&mut self) {
        match self.left.iter().map(|l| LEFT.saturating_sub(l.1.elapsed())).min() {
            Some(wait) => self.clock.restart(T::Left, wait.as_millis() as u64 + 500),
            None => self.clock.stop(T::Left),
        }
    }
    /// Sensors and network are only read while the settings are open.
    pub fn ask_status(&mut self) {
        if self.personal {
            let s = self.system;
            self.mail.job(move || s.status(), |b: &mut Bar, v| {
                let s = &v["status"];
                b.status = (s["network"] == true, s["ip"] == true, s["drive"].as_bool(), s["hotspot"] == true, s["remote"] == true)
            })
        }
    }
}
fn files(text: &str) -> Vec<File> {
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).map(|v| { let s = |k: &str| v[k].as_str().unwrap_or("").to_string(); File { name: s("name"), path: s("path"), place: s("place"), project: v["project"] == true } }).collect()
}
