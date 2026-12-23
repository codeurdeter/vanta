import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Services.Notifications
import Quickshell.Services.Pipewire
import Quickshell.Services.UPower
import Quickshell.Wayland
import "logic.js" as Logic

ShellRoot {
    id: root
    property bool personal: Quickshell.env("VANTA_PERSONAL_PROFILE") === "1"
    property bool expanded: true
    property bool editing: false
    property bool online: false
    property bool polling: false
    property int kelvin: 6500
    property var tabs: []
    property var windows: []
    property var chromeMap: ({})
    property var order: []
    property var items: []
    property var status: ({})
    property var screens: []
    property string page: ""
    property string pendingPower: ""
    // Bottom of the bar: levels and state always there, the rest in a drawer, the rare part under "Plus".
    property bool drawer: false
    property bool more: false
    onDrawerChanged: { pendingPower = ""; if (!drawer) more = false; else { zoomList.running = true; if (personal) statusPoll.running = true } }
    function toggleDrawer() { endEdit(); if (!expanded) { expanded = true; drawer = true } else drawer = !drawer }
    property var pins: []
    property var workspaces: []
    property int barWidth: 240
    property int revision: -1
    property bool settingsLoaded: false
    property string query: ""
    property bool newTab: false
    property var menuItem: null
    property var renamePin: null
    // Set while a page is being taken out of its Chrome window: {known, tabId, windowId, done}
    property var detaching: null
    // Set while a row is dragged.
    property var drag: null
    property real dragY: 0
    property int dropIndex: -1
    property string overKey: ""
    property string mergeKey: ""
    readonly property int rowHeight: 28
    readonly property color ink: "#ededf0"
    readonly property color dim: "#8b8b94"
    readonly property color accent: "#ffffff"
    readonly property color raised: "#101014"
    readonly property var focused: Logic.focusedClient(windows)
    readonly property var activeTab: focused ? tabs.find(t => t.paneActive && chromeMap[t.windowId] === focused.address) : undefined
    // "Ouvrir": the list replaces the open rows while something is being chosen.
    property bool listing: false
    property int choice: 0
    property var used: ({})
    readonly property var usual: defaultApps()
    readonly property bool choosing: editing && page === "" && (query !== "" || listing)
    readonly property var installed: choosing && !clipping ? Logic.byUse(DesktopEntries.applications.values.filter(e => !e.noDisplay && e.command.length && e.id !== "footclient" && e.id !== "foot-server")
        .map(e => ({id: e.id, name: e.id === "foot" ? "Terminal" : e.name, generic: e.genericName, icon: appIcon(e), entry: e})), used, usual) : []
    readonly property var choices: !choosing ? [] : clipping ? Logic.clipRows(query, clips) : Logic.choices(query, items, installed, actions)
    onQueryChanged: { choice = 0; pendingPower = "" }
    onChoosingChanged: choice = 0

    function defaultApps() {
        try { const a = JSON.parse(Quickshell.env("VANTA_APPS_JSON") || "[]"); return Array.isArray(a) ? a : [] } catch(e) { return [] }
    }
    function appIcon(e) { return Quickshell.iconPath(e.icon, "application-x-executable") }
    function iconFor(name) {
        const e = DesktopEntries.heuristicLookup(name)
        return Quickshell.iconPath(e && e.icon || name, "application-x-executable")
    }
    function run(args) { Quickshell.execDetached(["env", "-u", "VANTA_UI_TOKEN"].concat(args)) }
    // Chrome and the terminal stay loaded in the background, so opening them is immediate.
    property bool terminalReady: false
    function service(id) { return id === "google-chrome" ? online : id === "foot" ? terminalReady : null }
    function terminal(command) { run(terminalReady ? ["footclient"].concat(command) : ["foot"].concat(command)) }
    function launch(e) {
        page = ""; endEdit()
        setting("count_app", {id: e.id})
        if (e.id === "google-chrome") { const t = tabs.find(t => t.active), item = t && items.find(i => i.id === t.id); item ? open(item) : createTab("") }
        else if (e.id === "foot") terminal([])
        else if (e.runInTerminal) terminal(e.command)
        else run(e.command)
    }
    function valid(address) { return /^0x[0-9a-f]+$/i.test(address || "") }
    Hypr { id: hypr }
    function dispatch(calls) { hypr.ask("eval " + calls.map(c => "hl.dispatch(" + c + ")").join(" ")) }
    function focusCall(address) { return 'hl.dsp.focus({window="address:' + address + '"})' }
    function moveCall(address, view, follow) { return 'hl.dsp.window.move({workspace=' + view + ',window="address:' + address + '",follow=' + follow + '})' }

    // ---- What is on screen -------------------------------------------------------------
    function refresh() {
        chromeMap = Logic.mapWindows(tabs, windows, chromeMap)
        if (drag) return
        settlePins()
        const next = Logic.buildItems(tabs, pins.map(p => pinLinks.map[p.id]), windows, chromeMap, order)
        order = next.map(i => i.key)
        items = next
        settleDetach()
    }
    function open(item) {
        page = ""; endEdit()
        // The compositor changes the view at once. Chrome is told only when its page changes, and
        // never asks for the focus: that request could arrive after a later choice.
        if (valid(item.address)) dispatch([focusCall(item.address)])
        if (item.kind === "tab" && !(item.paneActive && valid(item.address))) send("activate_tab", {id: item.id, quick: valid(item.address)})
        expect(item)
    }
    // Mark the row now; the real state follows a moment later.
    function expect(item) {
        const w = windows.find(c => c.address === item.address)
        if (!w) return
        const last = w.focusHistoryID
        windowsText = ""
        windows = windows.map(c => c === w ? Object.assign({}, c, {focusHistoryID: 0}) : c.focusHistoryID >= 0 && c.focusHistoryID < last ? Object.assign({}, c, {focusHistoryID: c.focusHistoryID + 1}) : c)
        if (item.kind === "tab" && !item.paneActive) tabs = tabs.map(t => t.windowId === item.windowId && t.paneActive !== (t.id === item.id) ? Object.assign({}, t, {paneActive: t.id === item.id}) : t)
        refresh()
    }
    function close(item) {
        if (item.kind === "tab" && online) send("close_tab", {id: item.id})
        else if (valid(item.address)) dispatch(['hl.dsp.window.close({window="address:' + item.address + '"})'])
    }
    function closeCurrent() {
        if (activeTab && online) send("close_tab", {id: activeTab.id})
        else if (focused) dispatch(['hl.dsp.window.close({window="address:' + focused.address + '"})'])
    }
    // Give a page its own native window (no reload), then continue with its address.
    function ownWindow(item, done) {
        if (item.kind !== "tab") return done(item.address)
        const tab = tabs.find(t => t.id === item.id)
        if (!tab) return
        if (tabs.filter(t => t.windowId === tab.windowId).length === 1) { if (valid(chromeMap[tab.windowId])) done(chromeMap[tab.windowId]); return }
        awaitWindow(tab.id, tab.windowId, done)
        send("split_tab", {id: tab.id})
    }
    function awaitWindow(tabId, windowId, done) {
        detaching = {known: windows.map(w => w.address), tabId: tabId, windowId: windowId, done: done}
        detachTimeout.restart()
    }
    function settleDetach() {
        const d = detaching
        if (!d) return
        const tab = tabs.find(t => t.id === d.tabId)
        if (d.tabId !== null && (!tab || tab.windowId === d.windowId)) return
        const created = windows.find(w => Logic.isChrome(w) && !d.known.includes(w.address))
        if (!created) return
        detaching = null
        if (tab) { const map = Object.assign({}, chromeMap); map[tab.windowId] = created.address; chromeMap = map }
        d.done(created.address)
    }
    // Show `item` to the right of `target`. The rest of their Chrome windows stays where it was.
    function join(target, item) {
        if (!target || !item || target.key === item.key || detaching) return
        ownWindow(target, a => ownWindow(item, b => {
            const w = windows.find(c => c.address === a)
            if (!w || a === b) return
            order = Logic.moved(order, item.key, order.indexOf(target.key) + 1)
            place(b, w.workspace.id)
            dispatch([moveCall(b, w.workspace.id, true)])
        }))
    }
    // Update the list at once; the compositor confirms a moment later.
    function place(address, view) { windows = windows.map(w => w.address === address ? Object.assign({}, w, {workspace: {id: view, name: String(view)}}) : w) }
    function separate(item) {
        if (!valid(item.address)) return
        place(item.address, -1000 - parseInt(item.address.slice(-6), 16))
        dispatch([moveCall(item.address, '"emptynm"', false)])
        refresh()
    }
    function currentItem() { return items.find(i => i.active) }
    function beside(item) {
        if (item.view !== null) separate(item)
        else join(currentItem(), item)
    }
    function splitToggle() {
        const now = currentItem()
        if (!now) return
        if (now.view !== null) return items.filter(i => i.view === now.view && i.key !== now.key).forEach(separate)
        const last = windows.filter(w => w.address !== now.address && !w.floating).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0]
        // With everything in one Chrome window, take the next page of the list.
        join(now, last ? items.find(i => i.address === last.address && (i.kind === "window" || i.paneActive)) : Logic.neighbour(rows, now.key, 1))
    }
    function newPane() {
        const now = currentItem()
        if (!now) return send("new_pane")
        ownWindow(now, a => {
            awaitWindow(null, null, b => {
                const w = windows.find(c => c.address === a)
                if (w) dispatch([moveCall(b, w.workspace.id, true)])
            })
            send("new_pane")
        })
    }
    Timer { id: detachTimeout; interval: 5000; onTriggered: root.detaching = null }

    // ---- Dragging rows -----------------------------------------------------------------
    function dragMove(y) {
        dragY = y
        const at = (y + list.contentY) / rowHeight, i = Math.floor(at), over = items[i]
        const inside = over && over.key !== drag.key && at - i > .2 && at - i < .8 ? over.key : ""
        if (inside !== overKey) { overKey = inside; mergeKey = ""; inside ? hold.restart() : hold.stop() }
        dropIndex = Math.max(0, Math.min(items.length, Math.round(at)))
        edgeScroll.running = (y < 20 && list.contentY > 0) || (y > list.height - 20 && list.contentY < list.contentHeight - list.height)
    }
    function dragEnd() {
        const item = drag, target = items.find(i => i.key === mergeKey), index = dropIndex, rows = items
        cancelDrag()
        if (target) {
            // Already together: nothing to merge.
            if (item.view === null || item.view !== target.view) join(target, item)
            return refresh()
        }
        order = Logic.moved(order, item.key, index)
        // Leaving a side-by-side block by dropping outside of it.
        if (item.view !== null) {
            const block = rows.map((r, i) => r.view === item.view ? i : -1).filter(i => i >= 0)
            if (index < block[0] || index > block[block.length - 1] + 1) separate(item)
        }
        if (item.kind === "tab") setting("move_tab", {id: item.id, index: Logic.tabIndex(rows, order, item)})
        refresh()
    }
    function cancelDrag() { drag = null; overKey = ""; mergeKey = ""; dropIndex = -1; hold.stop(); edgeScroll.stop() }
    Timer { id: hold; interval: 500; onTriggered: root.mergeKey = root.overKey }
    Timer {
        id: edgeScroll; interval: 16; repeat: true
        onTriggered: { list.contentY = Math.max(0, Math.min(list.contentHeight - list.height, list.contentY + (root.dragY < 20 ? -6 : 6))); root.dragMove(root.dragY) }
    }

    // ---- Bridge ------------------------------------------------------------------------
    function request(path, method, data, done) {
        const x = new XMLHttpRequest()
        x.open(method, "http://127.0.0.1:9999" + path)
        x.setRequestHeader("X-Vanta-UI", Quickshell.env("VANTA_UI_TOKEN"))
        if (method === "POST") x.setRequestHeader("Content-Type", "application/json")
        x.onreadystatechange = function() { if (x.readyState === XMLHttpRequest.DONE) done(x) }
        x.send(data === null ? null : JSON.stringify(data))
    }
    function refreshTabs() {
        if (polling) return
        polling = true
        request("/ui/events?since=" + revision, "GET", null, function(x) {
            polling = false
            try {
                if (x.status !== 200) throw Error("bridge")
                const s = JSON.parse(x.responseText)
                online = s.online
                revision = s.revision
                if (s.settings) {
                    if (JSON.stringify(pins) !== JSON.stringify(s.settings.pins || [])) pins = s.settings.pins || []
                    if (JSON.stringify(workspaces) !== JSON.stringify(s.settings.workspaces || [])) workspaces = s.settings.workspaces || []
                    if (!sizing) barWidth = s.settings.width || 240
                    used = s.settings.used || {}
                    if (s.settings.clock) { clockFormat = s.settings.clock.format; if (JSON.stringify(dayNames) !== JSON.stringify(s.settings.clock.names)) dayNames = s.settings.clock.names }
                    if (!settingsLoaded) { expanded = !s.settings.compact; settingsLoaded = true }
                }
                tabs = online ? s.tabs : []
                refresh()
            } catch(e) { online = false; tabs = []; refresh() }
            eventRequest.restart()
        })
    }
    function send(op, data) {
        if (!online) return startChrome(data && data.url)
        request("/ui/command", "POST", Object.assign({op: op}, data || {}), function(x) { if (x.status !== 200) console.warn("Vanta command refused:", op, x.status) })
    }
    function setting(op, data) { request("/ui/command", "POST", Object.assign({op: op}, data || {}), function(x) {}) }
    function startChrome(url) {
        const chrome = windows.find(Logic.isChrome)
        if (chrome && !url) dispatch([focusCall(chrome.address)])
        else run([Quickshell.env("VANTA_CHROME_BIN") || "google-chrome-stable"].concat(url ? [url] : []))
    }
    // New pages go to a full view, never into a page that is shown side by side.
    function createTab(url) {
        const alone = tabs.find(t => t.paneActive && items.some(i => i.id === t.id && i.view === null))
        if (online && tabs.length && !alone) send("new_pane", url ? {url: url} : {})
        else send("create_tab", Object.assign(alone ? {windowId: activeTab && items.some(i => i.id === activeTab.id && i.view === null) ? activeTab.windowId : alone.windowId} : {}, url ? {url: url} : {}))
    }
    function favicon(u) {
        // Only accept embedded raster icons; no external image requests by the shell.
        return /^data:image\/(png|jpeg|webp|gif|x-icon|vnd.microsoft.icon);base64,/i.test(u || "") ? u : ""
    }
    // A pin follows its own tab, wherever that tab goes; the links survive a reload of the bar.
    // (as text: objects do not survive it)
    PersistentProperties { id: pinStore; reloadableId: "pins"; property string saved: "{}" }
    QtObject {
        id: pinLinks
        property var map: ({})
        property var known: []
        function keep() { pinStore.saved = JSON.stringify({map: map, known: known}) }
        function restore() { try { const s = JSON.parse(pinStore.saved); map = s.map || {}; known = s.known || [] } catch(e) {} }
    }
    Connections { target: pinStore; function onLoaded() { pinLinks.restore() } }
    property var pinWish: null
    Timer { id: pinWait; interval: 10000; onTriggered: root.pinWish = null }
    Timer { id: pinStart; interval: 10000 }
    function settlePins() {
        if (!online || !tabs.length) return
        const ids = tabs.map(t => t.id)
        // Only new ids: Chrome was restarted. Its pages come back within a few seconds.
        if (!ids.some(id => pinLinks.known.includes(id))) { pinLinks.map = {}; pinStart.restart() }
        const wish = pinWish && pinWish.pin && !pinWish.tab ? {pin: pinWish.pin, tab: ids.find(id => !pinWish.known.includes(id))} : pinWish
        const next = Logic.linkPins(pins, tabs, pinLinks.map, pinStart.running, wish)
        if (wish && wish.tab && Object.keys(next).some(k => next[k] === wish.tab)) pinWish = null
        const changed = JSON.stringify(next) !== JSON.stringify(pinLinks.map)
        if (changed) pinLinks.map = next
        if (changed || JSON.stringify(ids) !== JSON.stringify(pinLinks.known)) { pinLinks.known = ids; pinLinks.keep() }
        // The icon is kept with the pin, to show it while the page is closed.
        for (const p of pins) { const t = !p.icon && tabs.find(t => t.id === next[p.id]); if (t && favicon(t.favIconUrl)) setting("pin_icon", {pinId: p.id, icon: t.favIconUrl}) }
    }
    function pinTab(pin) { return tabs.find(t => t.id === pinLinks.map[pin.id]) }
    function openPin(pin) {
        const t = pinTab(pin), item = t && items.find(i => i.id === t.id)
        if (item) return open(item)
        // Already on its way: a second click must not open it twice.
        if (pinWish && pinWish.pin === pin.id) return
        pinWish = {pin: pin.id, known: tabs.map(t => t.id)}; pinWait.restart()
        createTab(pin.url)
    }
    function pinHome(pin) { const t = pinTab(pin); if (!t) return openPin(pin); send("activate_tab", {id: t.id}); send("navigate_active", {url: pin.url}) }

    // ---- Address field -----------------------------------------------------------------
    // Opening from the folded bar unfolds it only for the time of the choice.
    property bool foldBack: false
    function edit(fresh) {
        if (!expanded) { expanded = true; foldBack = true }
        page = ""; clipping = false; newTab = fresh || !activeTab; listing = newTab; query = ""
        address.text = newTab ? "" : activeTab.url
        editing = true
        address.forceActiveFocus(); address.select(address.length, 0)
    }
    property bool clickedAway: false
    function endEdit() {
        const typing = editing
        editing = false; listing = false; clipping = false; query = ""
        if (foldBack) { foldBack = false; expanded = false }
        // Otherwise the field would start editing again when the bar next gets the keyboard.
        keepFocus.forceActiveFocus()
        // Give the keyboard back to the window that had it, unless another one just took it.
        if (typing && !clickedAway && focused) dispatch([focusCall(focused.address)])
    }
    function goTo(url) {
        const fresh = newTab
        endEdit()
        // An empty new tab is used rather than opening a second one.
        if (fresh && !(activeTab && /^chrome:\/\/new/i.test(activeTab.url))) createTab(url); else send("navigate_active", {url: url})
    }
    function choose(row) {
        if (row.kind === "app") launch(row.app.entry)
        else if (row.kind === "clip") clipPaste(row.clip)
        else if (row.kind === "clear") { clips = []; endEdit(); run([clipTool, "clear"]) }
        else if (row.kind === "open") open(row.item)
        else if (row.kind === "web") goTo(row.url)
        // Turning off asks once more and stays in the list meanwhile.
        else if (row.kind === "action") { if (!row.action.power) { endEdit(); act(row.action) } else if (pendingPower !== row.action.id) pendingPower = row.action.id; else { endEdit(); turnOff(row.action.id) } }
        // A new page, with the keyboard still in the field to type its address.
        else { createTab(""); listing = false; panel.holdKeyboard() }
    }
    function submit() { if (clipping && !choices[choice]) return endEdit(); choosing && choices[choice] ? choose(choices[choice]) : goTo(Logic.toUrl(address.text)) }

    // Every command of the bar once: shown as a tile (short) or a line, and found by name in "Ouvrir".
    readonly property var actions: [
        // French words are kept as search aliases.
        {id: "wifi", tile: "Wi-Fi", text: "Wi-Fi", words: "network internet reseau connexion", glyph: "\uf1eb", on: !!status.network, tip: status.network || "Not connected", run: () => terminal(["-T", "Wi-Fi", "nmtui"])},
        {id: "bluetooth", tile: "Bluetooth", text: "Bluetooth", words: "headphones device casque", glyph: "\uf025", run: () => run(["blueman-manager"])},
        {id: "tailscale", tile: "Tailscale", text: "Tailscale", words: "vpn", glyph: "\uf6ff", on: !!status.ip, tip: status.ip ? "Turn off" : "Turn on", run: () => run(["tailscale", status.ip ? "down" : "up"])},
        {id: "drive", tile: "Drive", text: "Google Drive", words: "files cloud fichiers", glyph: "\uf0c2", on: !!status.drive, tip: status.drive ? "Connected · restart" : "Disconnected · restart", run: () => run(["systemctl", "--user", "restart", "rclone-drive.service"])},
        {id: "area", tile: "Area", text: "Capture an area", words: "screenshot zone", glyph: "\uf125", run: () => run(["vanta-shot", "area"])},
        {id: "screen", tile: "Screen", text: "Capture the screen", words: "screenshot ecran", glyph: "\uf030", run: () => run(["vanta-shot", "full"])},
        {id: "video", tile: recorder.running ? "Stop" : "Record", text: recorder.running ? "Stop recording" : "Record the screen", words: "video film", glyph: recorder.running ? "\uf04d" : "\uf03d", on: recorder.running, run: () => { recorder.running ? recorder.signal(2) : recorder.running = true }},
        {id: "keys", tile: "Keys", text: "Keyboard shortcuts", words: "help raccourcis touches", glyph: "\uf11c", on: page === "keys", run: () => show("keys")},
        {id: "suspend", tile: "Sleep", text: "Sleep", words: "suspend veille", glyph: "\uf236", power: true},
        {id: "hibernate", tile: "Hibernate", text: "Hibernate", words: "hiberner", glyph: "\uf7a2", power: true},
        {id: "reboot", tile: "Restart", text: "Restart the computer", words: "reboot redemarrer", glyph: "\uf2f9", power: true},
        {id: "poweroff", tile: "Shut down", text: "Shut down the computer", words: "power off eteindre arreter", glyph: "\uf011", power: true},
        {id: "clipboard", text: "Clipboard", words: "copy paste history presse papiers coller", glyph: "\uf0ea", run: () => clipOpen()},
        {id: "clock", text: "Date and time", words: "clock seconds format heure horloge", glyph: "\uf017", run: () => { expanded = true; clockOpen = true }},
        {id: "reopen", text: "Reopen closed tab", words: "chrome rouvrir onglet", glyph: "\uf2ea", run: () => send("undo_close")},
        {id: "gather", text: "Gather all tabs", words: "chrome window regrouper", glyph: "\uf5fd", run: () => send("merge_panes")},
    ].filter(a => personal || !a.tile || a.id === "keys")
    function act(a) { a.power ? power(a.id) : a.run() }

    // ---- Clipboard: Super+V lists what was copied; choosing pastes it ---------------------
    property var clips: []
    property bool clipping: false
    readonly property string clipTool: Quickshell.shellDir + "/clip.sh"
    function clipRead(line) {
        try { const c = JSON.parse(line); clips = (c.forget ? [] : [c]).concat(clips.filter(o => o.id !== (c.forget || c.id))) } catch(e) {}
    }
    function clipOpen() { if (clipping) return endEdit(); edit(true); clipping = true }
    function clipPaste(c) {
        const w = focused; endEdit()
        run([clipTool, "paste", c.id, w && /^(foot|kitty|footclient|alacritty)/i.test(w.class) ? "CTRL SHIFT" : "CTRL", w ? w.address : ""])
    }
    function clipForget(c) { clips = clips.filter(o => o.id !== c.id); run([clipTool, "forget", c.id]) }
    Process { running: root.personal; command: ["bash", "-c", '"$0" list; exec "$0" watch', root.clipTool]; stdout: SplitParser { onRead: line => root.clipRead(line) } }

    // ---- Date and time: one Qt format, set by choices or typed freely ---------------------
    property bool clockOpen: false
    property string clockFormat: "ddd d MMM HH:mm"
    property var dayNames: []
    readonly property var clockParts: Logic.clockParts(clockFormat)
    readonly property string clockText: Logic.clockText(clock.date, clockFormat, dayNames, (d, f) => d.toLocaleString(Qt.locale("en_US"), f))
    function setClock(format, names) { clockFormat = format; dayNames = names; setting("set_clock", {format: format, names: names}) }
    function clockPart(name, value) { const p = Object.assign({}, clockParts); p[name] = value; setClock(Logic.clockFormat(p), dayNames) }

    // ---- Notifications: shown in the bar for a moment, then kept behind the bell ----------
    property var fresh: []
    property bool quiet: false
    readonly property var notes: server.item ? server.item.trackedNotifications.values : []
    readonly property var freshNotes: notes.filter(n => fresh.includes(n.id)).reverse()
    function openNote(n) {
        const main = n.actions.find(a => a.identifier === "default"), name = (n.desktopEntry || n.appName).toLowerCase()
        const w = windows.find(w => (w.class || "").toLowerCase() === name)
        if (page === "notes") page = ""
        if (w && !main) dispatch([focusCall(w.address)])
        if (main) main.invoke(); else n.dismiss()
    }
    function settleNote(n) { fresh = fresh.filter(id => id !== n.id); if (n.transient) n.expire() }
    LazyLoader {
        id: server; active: root.personal
        NotificationServer {
            bodySupported: true; actionsSupported: true; imageSupported: true; persistenceSupported: true
            onNotification: n => {
                n.tracked = true
                if (!root.quiet || n.urgency === NotificationUrgency.Critical) root.fresh = root.fresh.filter(id => id !== n.id).concat([n.id])
                const old = trackedNotifications.values
                if (old.length > 60) old[0].expire()
            }
        }
    }

    // ---- Keyboard shortcuts (keys are set in hyprland.lua) -------------------------------
    // Several quick presses continue from the last row asked for, not from the one on screen.
    property string stepped: ""
    readonly property var rows: items.filter(i => !i.pinned || i.view !== null)
    Timer { id: stepping; interval: 400; onTriggered: root.stepped = "" }
    function step(by) {
        const now = currentItem(), next = Logic.neighbour(rows, stepped || (now ? now.key : ""), by)
        if (!next) return
        stepped = next.key; stepping.restart(); open(next)
    }
    function shift(by) {
        const now = currentItem()
        if (!now) return
        order = Logic.shifted(rows, now.key, by).concat(items.filter(i => !rows.includes(i)).map(i => i.key))
        if (now.kind === "tab") setting("move_tab", {id: now.id, index: Logic.tabIndex(rows, order, now)})
        refresh()
    }
    function resizeStep(by) {
        const line = dividers.find(l => l.vertical)
        if (line) { resizePane(line, Logic.nextRatio((line.at - line.from) / line.size, by)); settled.restart() }
    }
    component Key: GlobalShortcut { appid: "vanta" }
    Key { name: "open"; onPressed: root.choosing && root.listing && !root.clipping ? root.endEdit() : root.edit(true) }
    // The Windows key alone, told on release.
    Key { name: "super"; onReleased: root.choosing && root.listing && !root.clipping ? root.endEdit() : root.edit(true) }
    Key { name: "clipboard"; onPressed: root.clipOpen() }
    Key { name: "notes"; onPressed: root.show("notes") }
    Key { name: "address"; onPressed: root.edit(false) }
    Key { name: "next"; onPressed: root.step(1) }
    Key { name: "previous"; onPressed: root.step(-1) }
    Key { name: "down"; onPressed: root.shift(1) }
    Key { name: "up"; onPressed: root.shift(-1) }
    Key { name: "wider"; onPressed: root.resizeStep(1) }
    Key { name: "narrower"; onPressed: root.resizeStep(-1) }
    Key { name: "split"; onPressed: root.splitToggle() }
    Key { name: "pane"; onPressed: root.newPane() }
    Key { name: "merge"; onPressed: root.send("merge_panes") }
    Key { name: "bar"; onPressed: root.toggle() }
    Key { name: "night"; onPressed: root.night(root.kelvin === 6500 ? 3000 : 6500) }
    Key { name: "settings"; onPressed: root.toggleDrawer() }
    Key { name: "keys"; onPressed: root.show("keys") }
    Instantiator { model: 9; delegate: Key { required property int index; name: "row" + (index + 1); onPressed: { const i = root.rows[index]; if (i) root.open(i) } } }
    property var shortcuts: []
onPageChanged: if (page === "keys") hypr.ask("j/binds", text => { try { shortcuts = Logic.shortcuts(JSON.parse(text)) } catch(e) {} })

    property int brightness: -1
    Process {
        id: light; running: root.personal; command: ["brightnessctl", "-m", "-c", "backlight"]
        stdout: StdioCollector { onStreamFinished: { const f = text.trim().split(","); if (f.length < 5) return; root.brightness = parseInt(f[3]); lightFile.path = "/sys/class/backlight/" + f[0] + "/brightness" } }
    }
    FileView { id: lightFile; path: ""; watchChanges: true; onFileChanged: lightRead.restart() }
    Timer { id: lightRead; interval: 60; onTriggered: light.running = true }

    // ---- System ------------------------------------------------------------------------
    property bool sizing: false
    function sizeBar(w) {
        if (expanded !== w >= 110) { page = ""; endEdit(); expanded = w >= 110 }
        if (expanded) barWidth = Math.abs(w - 240) <= 12 ? 240 : Math.round(Math.max(180, Math.min(420, w)))
    }
    function toggle() { expanded = !expanded; page = ""; endEdit(); setting("set_bar", {compact: !expanded}) }
    function show(name) { expanded = true; endEdit(); pendingPower = ""; page = page === name ? "" : name }
    function night(k) { kelvin = k; run(k === 6500 ? ["hyprctl","hyprsunset","identity"] : ["hyprctl","hyprsunset","temperature",String(k)]) }
    // Asks once more before the session stops.
    function power(action) { if (pendingPower === action) { pendingPower = ""; turnOff(action) } else pendingPower = action }
    function turnOff(action) { run(action === "hibernate" ? ["vanta-hibernate"] : ["systemctl", action]) }
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var battery: UPower.displayDevice
    readonly property bool hasBattery: battery && battery.ready && battery.isLaptopBattery
    PwObjectTracker { objects: root.sink ? [root.sink] : [] }
    // Wakes up every second only when seconds are shown.
    SystemClock { id: clock; precision: /s/.test(root.clockFormat.replace(/'[^']*'/g, "")) ? SystemClock.Seconds : SystemClock.Minutes }

    Process { id: bridge; command: ["python3", Quickshell.env("VANTA_BRIDGE_SCRIPT")]; running: true; onExited: bridgeRestart.restart() }
    Timer { id: bridgeRestart; interval: 1000; onTriggered: bridge.running = true }
    property string windowsText: ""
    function readWindows() {
        hypr.ask("j/clients", text => {
            if (text === windowsText) return
            try { windows = JSON.parse(text); windowsText = text; refresh() } catch(e) {}
        })
    }
    Process {
        id: statusPoll
        command: ["vanta-status"]
        stdout: StdioCollector { onStreamFinished: { try { root.status = JSON.parse(text) } catch(e) {} } }
    }
    Process {
        id: zoomList
        command: ["vanta-zoom", "list"]
        stdout: StdioCollector { onStreamFinished: { try { root.screens = JSON.parse(text) } catch(e) {} } }
    }
    // Reads the state, and with restart=true starts the terminal server again first.
    Process {
        id: terminalPoll
        property bool restart: false
        command: ["sh", "-c", (restart ? "systemctl --user restart foot-server.service; " : "") + "systemctl --user is-active foot-server.service"]
        running: true
        stdout: StdioCollector { onStreamFinished: { root.terminalReady = text.trim() === "active"; terminalPoll.restart = false } }
    }
    Process { id: zoomSet; onExited: zoomList.running = true }
    Process { id: recorder; command: ["vanta-record"] }
    Timer { id: eventRequest; interval: root.online ? 50 : 1000; repeat: false; running: true; onTriggered: root.refreshTabs() }
    Socket {
        id: wmEvents
        path: Quickshell.env("XDG_RUNTIME_DIR") + "/hypr/" + Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") + "/.socket2.sock"
        connected: true
        parser: SplitParser { onRead: message => {
            // Some programs animate their title all the time: titles alone are read four times a second.
            if (message.startsWith("windowtitlev2>>")) { if (!titles.running) titles.start(); return }
            // A new title also repeats which window is active: only a real change counts.
            if (message.startsWith("activewindowv2>>")) { if (message === root.activeMessage) return; root.activeMessage = message }
            if (/^(openwindow|closewindow|activewindowv2|movewindowv2|workspacev2|fullscreen|configreloaded|changefloatingmode)>>/.test(message) && !wmDebounce.running) wmDebounce.start() } }
    }
    property string activeMessage: ""
    Timer { id: titles; interval: 250; onTriggered: root.readWindows() }
    // Events come in small bursts: one reading for each burst.
    Timer { id: wmDebounce; interval: 4; onTriggered: root.readWindows() }
    Timer { interval: wmEvents.connected ? 30000 : 3000; running: true; repeat: true; triggeredOnStart: true; onTriggered: { if (!wmEvents.connected) wmEvents.connected = true; wmDebounce.restart(); if (!terminalPoll.running) terminalPoll.running = true } }
    // Sensors and network are only read while the settings are open.
    Timer { interval: 3000; running: root.personal && root.drawer; repeat: true; onTriggered: if (!statusPoll.running) statusPoll.running = true }

    IpcHandler {
        target: "vanta"
        function toggle(): void { root.toggle() }
        function url(): void { root.edit(false) }
        function search(): void { root.edit(true) }
        function pane(): void { root.newPane() }
        function split(): void { root.splitToggle() }
        function close(): void { root.closeCurrent() }
        function merge(): void { root.send("merge_panes") }
        function night(): void { root.night(root.kelvin === 6500 ? 3000 : 6500) }
        function settings(): void { root.toggleDrawer() }
        function keys(): void { root.show("keys") }
    }

    component Caption: Text { Layout.fillWidth: true; Layout.topMargin: 6; leftPadding: 8; height: 20; font.pixelSize: 11; color: "#6b6b75"; elide: Text.ElideRight }
    component Field: TextInput {
        property string hint: ""
        property color hintColor: "#6b6b75"
        leftPadding: 8; rightPadding: 8; clip: true
        height: 28; verticalAlignment: TextInput.AlignVCenter
        color: root.ink; font.pixelSize: 12; selectByMouse: true; selectionColor: "#4a4a53"
        Rectangle { anchors.fill: parent; z: -1; color: "#141418" }
        Text { visible: !parent.text && !parent.activeFocus || !parent.text && parent.hint !== ""; anchors.fill: parent; leftPadding: 8; verticalAlignment: Text.AlignVCenter; text: parent.hint; color: parent.hintColor; font.pixelSize: 12; elide: Text.ElideRight }
    }

    PanelWindow {
        id: panel
        anchors { left: true; top: true; bottom: true }
        implicitWidth: root.expanded ? root.barWidth : 32
        exclusiveZone: implicitWidth
        color: "#0b0b0e"
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta"
        // The sidebar only takes the keyboard while something is typed in it.
        // Taken firmly at first (also from a shortcut), then kept only until something else is clicked.
        WlrLayershell.keyboardFocus: !root.editing ? WlrKeyboardFocus.None : taking ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.OnDemand
        property bool taking: false
        Connections { target: root; function onEditingChanged() { panel.taking = root.editing; if (root.editing) taken.restart() } }
        function holdKeyboard() { taking = true; taken.restart() }
        Timer { id: taken; interval: 150; onTriggered: panel.taking = false }
        Item { id: keepFocus }


        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            // Navigation and address on one line. While editing, the full address unfolds.
            RowLayout {
                visible: root.expanded
                Layout.fillWidth: true
                spacing: 0
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf053"; tip: "Back"; enabled: !!root.activeTab; onClicked: root.send("go_back") }
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf054"; tip: "Forward"; enabled: !!root.activeTab; onClicked: root.send("go_forward") }
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf2f9"; tip: "Reload"; enabled: !!root.activeTab; onClicked: root.send("reload") }
                Field {
                    id: address
                    Layout.fillWidth: true
                    Layout.preferredHeight: root.editing ? Math.min(118, Math.max(28, contentHeight + 10)) : 28
                    wrapMode: TextInput.WrapAnywhere
                    hint: root.clipping ? "Clipboard" : root.editing ? "Address, search or app" : root.activeTab ? Logic.shortUrl(root.activeTab.url) || "Search" : "Search"
                    hintColor: root.activeTab && !root.editing ? "#c4c4cc" : "#6b6b75"
                    onActiveFocusChanged: if (activeFocus && !root.editing) root.edit(false)
                    onTextEdited: root.query = text.trim()
                    onAccepted: root.submit()
                    Keys.onEscapePressed: root.endEdit()
                    Keys.onPressed: event => {
                        const by = event.key === Qt.Key_Down || event.key === Qt.Key_Tab ? 1 : event.key === Qt.Key_Up || event.key === Qt.Key_Backtab ? -1 : 0
                        if (!by || !root.choosing) return
                        root.choice = Math.max(0, Math.min(root.choices.length - 1, root.choice + by))
                        event.accepted = true
                    }
                    Connections { target: root; function onEditingChanged() { if (!root.editing) address.text = "" } }
                }
            }

            // Pinned pages
            GridLayout {
                visible: root.pins.length > 0 && root.page === "" && !root.choosing
                Layout.fillWidth: true
                rowSpacing: 0; columnSpacing: 0
                columns: root.expanded ? Math.max(1, Math.floor(root.barWidth / 34)) : 1
                Repeater {
                    model: root.pins
                    delegate: MouseArea {
                        id: pin
                        required property var modelData
                        readonly property var tab: root.pinTab(modelData)
                        readonly property bool on: !!tab && !!root.activeTab && tab.id === root.activeTab.id
                        Layout.fillWidth: true
                        implicitHeight: 30
                        hoverEnabled: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        onContainsMouseChanged: containsMouse ? Tip.show(modelData.name, pin) : Tip.hide(pin)
                        onClicked: mouse => mouse.button === Qt.RightButton ? root.openMenu({pin: modelData}, pin) : root.openPin(modelData)
                        Icon { id: pinImage; anchors.centerIn: parent; width: 16; height: 16; sourceSize: Qt.size(32, 32); source: root.favicon(pin.tab && pin.tab.favIconUrl) || root.favicon(pin.modelData.icon); opacity: pin.on || pin.containsMouse ? 1 : pin.tab ? .85 : .4 }
                        Text { anchors.centerIn: parent; visible: pinImage.status !== Image.Ready; text: "\uf0ac"; color: pin.on || pin.containsMouse ? root.ink : root.dim; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 13 } }
                        Rectangle { visible: pin.on; width: parent.width; height: 2; anchors.bottom: parent.bottom; color: root.accent }
                    }
                }
            }

            Line { visible: root.expanded && root.page === "" && !root.choosing; Layout.fillWidth: true; glyph: "\u002b"; text: "Open"; onClicked: root.edit(true) }
            Glyph { visible: !root.expanded; Layout.fillWidth: true; glyph: "\u002b"; tip: "Open"; onClicked: root.edit(true) }

            // Everything that is open
            ListView {
                id: list
                visible: root.page === "" && !root.choosing
                Layout.fillHeight: true
                Layout.fillWidth: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: ScriptModel { values: root.items; objectProp: "key" }
                delegate: MouseArea {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool merging: root.mergeKey === modelData.key
                    readonly property bool dragged: !!root.drag && root.drag.key === modelData.key
                    readonly property string picture: modelData.kind === "tab" ? root.favicon(modelData.icon) : root.iconFor(modelData.app)
                    property real pressY: 0
                    width: ListView.view.width
                    height: modelData.pinned && modelData.view === null ? 0 : root.rowHeight
                    visible: height > 0
                    opacity: dragged ? .35 : 1
                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                    preventStealing: true
                    onPressed: mouse => pressY = mouse.y
                    onPositionChanged: mouse => {
                        if (!(pressedButtons & Qt.LeftButton)) return
                        if (!root.drag && Math.abs(mouse.y - pressY) > 6) root.drag = modelData
                        if (root.drag) root.dragMove(mapToItem(list, 0, mouse.y).y)
                    }
                    onReleased: mouse => {
                        if (root.drag) return root.dragEnd()
                        if (!containsMouse) return
                        if (mouse.button === Qt.LeftButton) root.open(modelData)
                        else if (mouse.button === Qt.MiddleButton) root.close(modelData)
                        else root.openMenu(modelData, row)
                    }
                    onCanceled: root.cancelDrag()
                    HoverHandler { id: hover }
                    // What is on screen: green edge. Shown together: one continuous edge.
                    Rectangle { width: 2; height: parent.height; color: row.modelData.active ? root.accent : "#55555e"; visible: row.modelData.shown }
                    Rectangle { width: 2; height: parent.height; color: "#3a3a42"; visible: row.modelData.block !== "" && !row.modelData.shown }
                    // Filling line while a row is held over another one, then ready to merge.
                    Rectangle { anchors.fill: parent; color: "#33333c"; visible: row.merging; z: -1 }
                    Rectangle {
                        height: 2; anchors.bottom: parent.bottom; color: root.accent
                        visible: root.overKey === row.modelData.key
                        width: 0
                        onVisibleChanged: if (visible) fill.restart(); else { fill.stop(); width = 0 }
                        NumberAnimation on width { id: fill; running: false; from: 0; to: row.width; duration: 500 }
                    }
                    Icon { id: face; x: 8; width: 16; height: 16; anchors.verticalCenter: parent.verticalCenter; sourceSize: Qt.size(32, 32); source: row.picture; asynchronous: true; opacity: row.modelData.discarded ? .4 : 1 }
                    Text {
                        visible: face.status !== Image.Ready
                        x: 8; width: 16; height: parent.height
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                        text: "\uf0ac"; color: "#55555e"
                        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 }
                    }
                    Text {
                        visible: root.expanded
                        anchors { left: parent.left; leftMargin: 30; right: tools.left; top: parent.top; bottom: parent.bottom }
                        verticalAlignment: Text.AlignVCenter
                        text: row.merging ? "Show side by side" : row.modelData.title
                        elide: Text.ElideRight; textFormat: Text.PlainText
                        font { pixelSize: 12; weight: row.modelData.active ? Font.DemiBold : Font.Normal }
                        color: row.modelData.shown || hover.hovered || row.merging ? root.ink : row.modelData.discarded ? "#5c5c66" : "#a1a1aa"
                    }
                    Row {
                        id: tools
                        visible: root.expanded
                        anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
                        Glyph { visible: row.modelData.kind === "tab" && (row.modelData.audible || row.modelData.muted); width: 22; height: parent.height; size: 10; glyph: row.modelData.muted ? "\uf6a9" : "\uf028"; onClicked: root.send("mute_tab", {id: row.modelData.id}) }
                        Glyph { visible: hover.hovered && !root.drag && (row.modelData.view !== null || !row.modelData.active); width: 22; height: parent.height; size: 11; on: row.modelData.view !== null; glyph: "\uf0db"; onClicked: root.beside(row.modelData) }
                        Glyph { width: 24; height: parent.height; size: 12; idle: hover.hovered ? "#c4c4cc" : "#55555e"; glyph: "\uf00d"; onClicked: root.close(row.modelData) }
                    }
                }
                Text {
                    visible: root.expanded && !root.tabs.length
                    y: Math.max(list.contentHeight, 0) + 8; width: parent.width; padding: 8
                    wrapMode: Text.Wrap; font.pixelSize: 12; color: "#6b6b75"
                    text: root.online ? "Chrome is ready, with no window open." : root.windows.some(Logic.isChrome) ? "Connecting to Chrome…" : "Chrome is stopped. Open starts it again."
                }
                // Where the dragged row will land, and the row itself under the pointer.
                Rectangle { visible: !!root.drag && root.mergeKey === ""; width: parent.width; height: 2; color: root.accent; y: Math.min(parent.height - 2, Math.max(0, root.dropIndex * root.rowHeight - list.contentY - 1)); z: 5 }
                Rectangle {
                    visible: !!root.drag; z: 6; width: parent.width; height: root.rowHeight; y: root.dragY - height / 2; color: "#e617171b"
                    Text { anchors.fill: parent; leftPadding: 30; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText; text: root.drag ? root.drag.title : ""; color: "#ffffff"; font.pixelSize: 12 }
                }
            }

            // What can be opened. Enter takes the marked row, arrows move the mark.
            ListView {
                id: results
                visible: root.choosing
                Layout.fillHeight: true; Layout.fillWidth: true
                clip: true; boundsBehavior: Flickable.StopAtBounds
                model: ScriptModel { values: root.choices; objectProp: "key" }
                currentIndex: root.choice
                highlightMoveDuration: 0
                delegate: Line {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property var item: modelData.item || null
                    readonly property string picture: modelData.app ? modelData.app.icon : !item ? "" : item.kind === "tab" ? root.favicon(item.icon) : root.iconFor(item.app)
                    readonly property var ready: modelData.app ? root.service(modelData.app.id) : null
                    width: ListView.view.width
                    text: modelData.action && modelData.action.power && root.pendingPower === modelData.action.id ? "Press Enter to confirm" : modelData.clip && modelData.clip.image ? "" : modelData.text; icon: picture
                    glyph: picture ? "" : modelData.action ? modelData.action.glyph : modelData.kind === "clip" ? (modelData.clip.image ? "" : "\uf0ea") : modelData.kind === "clear" ? "\uf1f8" : modelData.kind === "new" ? "\u002b" : modelData.kind === "web" && modelData.text.startsWith("Rechercher") ? "\uf002" : "\uf0ac"
                    value: item ? "open" : ready === null ? "" : ready ? "ready" : "stopped"
                    implicitHeight: thumb.visible ? 60 : 28; reserve: modelData.kind === "clip" ? 24 : 0
                    onClicked: root.choose(modelData)
                    Icon { id: thumb; visible: !!row.modelData.clip && !!row.modelData.clip.image; x: 8; y: 3; width: parent.width - 40; height: 54; fillMode: Image.PreserveAspectFit; horizontalAlignment: Image.AlignLeft; sourceSize.height: 108; asynchronous: true; source: visible ? "file://" + row.modelData.clip.image : "" }
                    Glyph { visible: row.modelData.kind === "clip"; anchors { right: parent.right; verticalCenter: parent.verticalCenter } implicitWidth: 26; size: 10; glyph: "\uf00d"; idle: "#55555e"; onClicked: root.clipForget(row.modelData.clip) }
                    Rectangle { z: -1; anchors.fill: parent; visible: row.index === root.choice; color: "#1b1b20"; Rectangle { width: 2; height: parent.height; color: root.accent } }
                }
            }

            // Keyboard shortcuts, read from the running configuration
            Line { visible: root.page === "keys"; Layout.fillWidth: true; glyph: "\uf053"; text: "Keyboard shortcuts"; onClicked: root.page = "" }
            ListView {
                visible: root.page === "keys"
                Layout.fillHeight: true; Layout.fillWidth: true
                clip: true; boundsBehavior: Flickable.StopAtBounds
                model: visible ? root.shortcuts : []
                delegate: Item {
                    required property var modelData
                    width: ListView.view.width; height: 24
                    Text { anchors { left: parent.left; right: combo.left; leftMargin: 8; rightMargin: 6; verticalCenter: parent.verticalCenter } text: parent.modelData.text; elide: Text.ElideRight; font.pixelSize: 11; color: "#c4c4cc" }
                    Text { id: combo; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } text: parent.modelData.keys; font.pixelSize: 11; color: "#8b8b94" }
                }
            }

            // Every notification that was not removed
            RowLayout {
                visible: root.page === "notes"; Layout.fillWidth: true; spacing: 0
                Line { Layout.fillWidth: true; glyph: "\uf053"; text: root.notes.length ? "Notifications" : "No notifications"; onClicked: root.page = "" }
                Glyph { glyph: root.quiet ? "\uf1f6" : "\uf0f3"; on: root.quiet; tip: root.quiet ? "Do not disturb: on" : "Do not disturb"; onClicked: root.quiet = !root.quiet }
                Glyph { glyph: "\uf1f8"; enabled: root.notes.length > 0; tip: "Clear all"; onClicked: { root.notes.slice().forEach(n => n.dismiss()); root.page = "" } }
            }
            ListView {
                visible: root.page === "notes"
                Layout.fillHeight: true; Layout.fillWidth: true
                clip: true; boundsBehavior: Flickable.StopAtBounds; spacing: 1
                model: ScriptModel { values: root.page === "notes" ? root.notes.slice().reverse() : [] }
                delegate: Note { required property var modelData; width: ListView.view.width; entry: modelData; lines: 8; onOpened: root.openNote(modelData) }
            }
            // New ones take their place at the bottom of the bar for a few seconds; the pointer holds them.
            Repeater {
                model: ScriptModel { values: root.expanded && root.page !== "notes" ? root.freshNotes.slice(0, 3) : [] }
                delegate: Note {
                    id: fresh
                    required property var modelData
                    Layout.fillWidth: true; Layout.bottomMargin: 1
                    entry: modelData
                    onOpened: root.openNote(modelData)
                    readonly property string words: modelData.summary + modelData.body
                    onWordsChanged: if (life.running) life.restart()
                    Timer { id: life; interval: 8000; running: !fresh.containsMouse && fresh.modelData.urgency !== NotificationUrgency.Critical; onTriggered: root.settleNote(fresh.modelData) }
                }
            }
            // Drawer: opens above the last lines, the open pages stay visible.
            Flickable {
                visible: root.expanded && root.drawer
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(contentHeight, panel.height * .62)
                clip: true; boundsBehavior: Flickable.StopAtBounds
                contentHeight: settings.implicitHeight
                Rectangle { width: parent.width; height: parent.height; color: root.raised }
                ColumnLayout {
                    id: settings
                    width: parent.width; spacing: 0

                    // Rare settings, above the usual ones so that nothing moves under the pointer.
                    ColumnLayout {
                        visible: root.more
                        Layout.fillWidth: true; spacing: 0
                        Line { Layout.fillWidth: true; glyph: "\uf0ac"; text: "Chrome"; on: root.online; value: root.online ? "ready" : "start"; onClicked: if (!root.online) root.startChrome("") }
                        Line { visible: root.personal; Layout.fillWidth: true; glyph: "\uf120"; text: "Terminal"; on: root.terminalReady; value: root.terminalReady ? "ready" : "start"; onClicked: if (!root.terminalReady) { terminalPoll.restart = true; terminalPoll.running = true } }
                        Level { Layout.fillWidth: true; glyph: "\uf186"; unit: " K"; from: 2000; to: 6500; value: root.kelvin; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); onSettled: v => root.night(v > 6400 ? 6500 : Math.round(v / 100) * 100) }
                        Repeater { model: root.actions.filter(a => !a.tile); delegate: Line { required property var modelData; Layout.fillWidth: true; glyph: modelData.glyph; text: modelData.text; onClicked: root.act(modelData) } }
                        Field { id: groupName; Layout.fillWidth: true; Layout.preferredHeight: 28; hint: "Save open pages as…"; onActiveFocusChanged: root.editing = activeFocus; onAccepted: { if (text.trim()) root.setting("save_workspace", {name: text}); text = ""; focus = false } Keys.onEscapePressed: { text = ""; focus = false } }
                        Repeater {
                            model: root.workspaces
                            delegate: RowLayout {
                                id: group
                                required property var modelData
                                Layout.fillWidth: true; spacing: 0
                                Line { Layout.fillWidth: true; glyph: "\uf07c"; text: group.modelData.name; onClicked: root.send("restore_workspace", {name: group.modelData.name}) }
                                Glyph { glyph: "\uf00d"; idle: "#55555e"; onClicked: root.setting("delete_workspace", {name: group.modelData.name}) }
                            }
                        }
                    }
                    Line { Layout.fillWidth: true; implicitHeight: 24; glyph: root.more ? "\uf078" : "\uf077"; text: root.more ? "Less" : "More"; onClicked: root.more = !root.more }

                    Repeater {
                        model: root.screens
                        delegate: ColumnLayout {
                            id: zoomRow
                            required property var modelData
                            Layout.fillWidth: true; spacing: 0
                            function apply(percent) { zoomSet.command = ["vanta-zoom", "set", String(percent), modelData.name]; zoomSet.running = true }
                            Caption { text: "Screen zoom" + (root.screens.length > 1 ? " · " + zoomRow.modelData.name : "") }
                            RowLayout {
                                Layout.fillWidth: true; spacing: 0
                                Glyph { implicitWidth: 24; implicitHeight: 26; Layout.alignment: Qt.AlignTop; size: 10; glyph: "\uf068"; onClicked: zoomBar.step(-5) }
                                ZoomBar { id: zoomBar; Layout.fillWidth: true; value: zoomRow.modelData.percent; onPicked: percent => zoomRow.apply(percent) }
                                Glyph { implicitWidth: 24; implicitHeight: 26; Layout.alignment: Qt.AlignTop; size: 10; glyph: "\u002b"; onClicked: zoomBar.step(5) }
                                // The value can also be typed.
                                Field {
                                    id: zoomText
                                    Layout.preferredWidth: 46; Layout.preferredHeight: 26; Layout.alignment: Qt.AlignTop
                                    leftPadding: 4; rightPadding: 4; horizontalAlignment: TextInput.AlignHCenter
                                    readonly property string shown: zoomBar.wanted + " %"
                                    onShownChanged: if (!activeFocus) text = shown
                                    Component.onCompleted: text = shown
                                    onActiveFocusChanged: { if (activeFocus) { root.editing = true; text = String(zoomBar.wanted); selectAll() } else text = shown }
                                    onAccepted: { const v = parseInt(text); focus = false; root.endEdit(); if (v) zoomRow.apply(Math.max(50, Math.min(250, v))) }
                                    Keys.onEscapePressed: { focus = false; root.endEdit() }
                                }
                            }
                        }
                    }

                    RowLayout {
                        visible: root.personal; Layout.fillWidth: true; Layout.topMargin: 4; spacing: 0
                        Repeater {
                            model: [["Quiet", PowerProfile.PowerSaver], ["Balanced", PowerProfile.Balanced], ["Fast", PowerProfile.Performance]]
                            delegate: Line { required property var modelData; Layout.fillWidth: true; Layout.preferredWidth: 1; centered: true; text: modelData[0]; on: PowerProfiles.profile === modelData[1]; onClicked: PowerProfiles.profile = modelData[1] }
                        }
                    }

                    GridLayout {
                        Layout.fillWidth: true; Layout.bottomMargin: 4
                        columns: 4; rowSpacing: 0; columnSpacing: 0; uniformCellWidths: true
                        Repeater {
                            model: root.actions.filter(a => a.tile)
                            delegate: Tile {
                                required property var modelData
                                readonly property bool asked: !!modelData.power && root.pendingPower === modelData.id
                                Layout.fillWidth: true
                                glyph: modelData.glyph; on: !!modelData.on; tip: modelData.tip || modelData.text
                                warn: asked; text: asked ? "Sure?" : modelData.tile
                                onClicked: root.act(modelData)
                            }
                        }
                    }
                }
            }
            // Always there: brightness and sound
            RowLayout {
                visible: root.expanded && root.personal
                Layout.fillWidth: true; spacing: 1
                Level { visible: root.brightness >= 0; Layout.fillWidth: true; Layout.preferredWidth: 1; implicitHeight: 26; glyph: root.kelvin === 6500 ? "\uf185" : "\uf186"; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); from: 5; value: Math.max(5, root.brightness); onPicked: v => root.run(["brightnessctl", "-q", "-c", "backlight", "set", v + "%"]) }
                Level {
                    readonly property var audio: root.sink ? root.sink.audio : null
                    visible: !!audio; Layout.fillWidth: true; Layout.preferredWidth: 1; implicitHeight: 26
                    glyph: audio && audio.muted ? "\uf026" : "\uf028"; off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
                    onTapped: audio.muted = !audio.muted
                    onPicked: v => { audio.muted = false; audio.volume = v / 100 }
                }
            }
            // Date and time editor
            ColumnLayout {
                visible: root.expanded && root.clockOpen
                Layout.fillWidth: true; spacing: 0
                component Pick: RowLayout {
                    id: pick
                    property string name
                    property var options
                    Layout.fillWidth: true; spacing: 0
                    Repeater { model: pick.options; delegate: Line { required property var modelData; Layout.fillWidth: true; Layout.preferredWidth: 1; implicitHeight: 24; centered: true; text: modelData[0]; on: root.clockParts[pick.name] === modelData[1]; onClicked: root.clockPart(pick.name, modelData[1]) } }
                }
                Pick { name: "day"; options: [["No day", ""], ["Tue", "ddd"], ["Tuesday", "dddd"]] }
                Pick { name: "date"; options: [["No date", ""], ["23/12", "dd/MM"], ["23 Dec", "d MMM"], ["Long", "d MMMM"]] }
                Pick { name: "year"; options: [["No year", false], ["Year", true]] }
                Pick { name: "seconds"; options: [["No seconds", false], ["Seconds", true]] }
                Pick { name: "half"; options: [["24 h", false], ["12 h", true]] }
                Field {
                    Layout.fillWidth: true; Layout.preferredHeight: 26; text: root.clockFormat
                    onActiveFocusChanged: { root.editing = activeFocus; if (!activeFocus) text = Qt.binding(() => root.clockFormat) }
                    onAccepted: { root.setClock(text.trim() || "HH:mm", root.dayNames); root.endEdit() }
                    Keys.onEscapePressed: root.endEdit()
                }
                Field {
                    Layout.fillWidth: true; Layout.preferredHeight: 26; Layout.topMargin: 1; hint: "Own day names: Mon, Tue, Wed…"; text: root.dayNames.join(", ")
                    onActiveFocusChanged: { root.editing = activeFocus; if (!activeFocus) text = Qt.binding(() => root.dayNames.join(", ")) }
                    onAccepted: { root.setClock(root.clockFormat, Logic.sevenNames(text)); root.endEdit() }
                    Keys.onEscapePressed: root.endEdit()
                }
            }
            // Date, state and tools: one line, or two when the date is long
            GridLayout {
                id: foot
                readonly property int tools: 2 + (moon.visible ? 1 : 0) + (bell.visible ? 1 : 0) + (root.personal ? 1 : 0)
                readonly property bool tall: root.expanded && dateText.implicitWidth + (charge.visible ? charge.contentWidth + 10 : 0) + 26 * tools > root.barWidth
                Layout.fillWidth: true
                // On two lines the tools share the whole width.
                columns: tall ? tools : root.expanded ? tools + 3 : 1
                uniformCellWidths: tall
                rowSpacing: 0; columnSpacing: 0
                Text {
                    id: dateText
                    Layout.preferredHeight: !root.expanded ? 18 : foot.tall ? 24 : 28; Layout.fillWidth: !root.expanded || foot.tall; Layout.columnSpan: foot.tall ? foot.tools - (root.hasBattery ? 1 : 0) : 1
                    leftPadding: root.expanded ? 8 : 0; horizontalAlignment: root.expanded ? Text.AlignLeft : Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 9
                    text: root.expanded ? root.clockText : Qt.formatDateTime(clock.date, "HH:mm"); textFormat: Text.PlainText
                    color: dateHit.containsMouse || root.clockOpen ? "#ffffff" : root.ink; font { pixelSize: root.expanded ? 12 : 10; features: ({tnum: 1}) }
                    MouseArea { id: dateHit; anchors.fill: parent; hoverEnabled: true; onContainsMouseChanged: containsMouse && !root.expanded ? Tip.show(root.clockText, dateHit) : Tip.hide(dateHit); onClicked: { if (!root.expanded) { root.expanded = true; root.clockOpen = true } else root.clockOpen = !root.clockOpen } }
                }
                Text { id: charge; visible: root.hasBattery; Layout.preferredHeight: root.expanded ? 24 : 18; Layout.fillWidth: !root.expanded || foot.tall; leftPadding: root.expanded ? 10 : 0; rightPadding: foot.tall ? 8 : 0; horizontalAlignment: foot.tall ? Text.AlignRight : Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: root.hasBattery ? Math.round(root.battery.percentage * 100) + (root.expanded ? " %" : "") : ""; color: root.hasBattery && UPower.onBattery && root.battery.percentage < .15 ? "#ffffff" : root.dim; font.pixelSize: root.expanded ? 12 : 10 }
                Item { visible: root.expanded && !foot.tall; Layout.fillWidth: true; Layout.columnSpan: root.hasBattery ? 1 : 2; implicitHeight: 26 }
                Glyph {
                    id: bell
                    visible: root.expanded ? root.notes.length > 0 || root.quiet || root.page === "notes" : root.notes.length > 0
                    Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26
                    glyph: root.quiet ? "\uf1f6" : "\uf0f3"; badge: root.notes.length || ""; tip: "Notifications"; on: root.page === "notes"; onClicked: root.show("notes")
                }
                Glyph { visible: root.expanded && root.personal; Layout.fillWidth: foot.tall; implicitWidth: 26; glyph: "\uf0ea"; tip: "Clipboard"; on: root.clipping; onClicked: root.clipOpen() }
                // Unfolded, the brightness icon is the switch.
                Glyph { id: moon; visible: !root.expanded || !root.personal || root.brightness < 0; Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: "\uf186"; tip: "Night light"; on: root.kelvin !== 6500; onClicked: root.night(root.kelvin === 6500 ? 3000 : 6500) }
                Glyph { Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: root.drawer && root.expanded ? "\uf078" : "\uf077"; tip: "Settings"; on: root.drawer && root.expanded; onClicked: root.toggleDrawer() }
                Glyph { Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: root.expanded ? "\uf100" : "\uf101"; tip: root.expanded ? "Fold the bar" : "Unfold the bar"; onClicked: root.toggle() }
            }
        }
        // Edge of the bar: drag to resize, normal size at 240, all the way left to fold it.
        Sash {
            id: edge
            property real wanted: 0
            anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
            width: 4
            onPressed: { root.sizing = true; wanted = panel.width }
            onPositionChanged: mouse => { if (pressed) { wanted = mapToItem(null, mouse.x, 0).x; if (!edgeRate.running) edgeRate.start() } }
            onReleased: { edgeRate.stop(); if (Math.abs(wanted - panel.width) > 1) root.sizeBar(wanted); root.sizing = false; root.setting("set_bar", {width: root.barWidth, compact: !root.expanded}) }
            onCanceled: { edgeRate.stop(); root.sizing = false }
            Timer { id: edgeRate; interval: 33; onTriggered: root.sizeBar(edge.wanted) }
        }
    }
    PopupWindow {
        visible: Tip.text !== ""
        anchor { window: panel; rect.x: panel.width; rect.y: Tip.at }
        implicitWidth: tipText.implicitWidth + 16; implicitHeight: 24
        color: "#17171b"
        mask: Region {}
        Text { id: tipText; anchors.centerIn: parent; text: Tip.text; color: root.ink; font.pixelSize: 12 }
    }

    // ---- Dividers between panes, and the shield above Chrome ---------------------------
    readonly property var dividers: Logic.dividers(windows)
    readonly property var screenOf: { const w = focused; return w && Quickshell.screens.find(s => w.at[0] >= s.x && w.at[0] < s.x + s.width && w.at[1] >= s.y && w.at[1] < s.y + s.height) || Quickshell.screens[0] }
    function resizePane(line, ratio) {
        if (line.vertical) dispatch(['hl.dsp.layout("mfact exact ' + ratio.toFixed(4) + '")'])
        else {
            // Relative steps from the last edge asked for, not from the last one read.
            const target = Math.round(line.from + ratio * line.size)
            dispatch(['hl.dsp.window.resize({x=0,y=' + (target - heldEdge) + ',relative=true,window="address:' + line.address + '"})'])
            heldEdge = target
        }
    }
    // While a divider is held: {line, ratio, label}, and the lines as they were when it was taken.
    property var held: null
    property var heldLines: []
    property int heldEdge: 0
    readonly property var gripLines: held ? heldLines : dividers
    // The compositor does not announce resizes: read the result.
    Timer { id: settled; property int left: 0; interval: 80; repeat: true; onRunningChanged: if (running) left = 4; onTriggered: { root.readWindows(); if (--left <= 0) stop() } }
    // Resizing real windows is limited to about 30 steps per second.
    Timer { id: resizeRate; interval: 33; onTriggered: if (root.held) root.resizePane(root.held.line, root.held.ratio) }
    Variants {
        model: [0, 1, 2, 3]
        PanelWindow {
            id: grip
            required property int modelData
            readonly property var line: root.gripLines[modelData] || null
            readonly property bool vertical: !line || line.vertical
            visible: !!line
            screen: root.screenOf
            anchors { left: true; top: true }
            margins {
                left: !line ? 0 : (vertical ? line.at - 3 : line.start) - screen.x
                top: !line ? 0 : (vertical ? line.start : line.at - 3) - screen.y
            }
            implicitWidth: !line || vertical ? 6 : line.length
            implicitHeight: line && vertical ? line.length : 6
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "vanta-divider"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            Sash {
                anchors.fill: parent
                vertical: grip.vertical
                onPressed: { root.heldLines = root.dividers; root.heldEdge = grip.line.at; root.held = {line: grip.line, ratio: (grip.line.at - grip.line.from) / grip.line.size, label: ""} }
                onPositionChanged: mouse => {
                    if (!root.held) return
                    const l = root.held.line, s = Logic.snap((l.at - 3 + (l.vertical ? mouse.x : mouse.y) - l.from) / l.size, l.size)
                    const change = s.ratio !== root.held.ratio
                    root.held = {line: l, ratio: s.ratio, label: s.label}
                    if (change && !resizeRate.running) resizeRate.start()
                }
                onReleased: { if (root.held && resizeRate.running) { resizeRate.stop(); root.resizePane(root.held.line, root.held.ratio) } root.held = null ; settled.restart() }
                onCanceled: root.held = null
                // Double click: equal halves.
                onDoubleClicked: { const l = grip.line; root.held = null; if (l && l.vertical) root.resizePane(l, .5); settled.restart() }
            }
        }
    }
    PanelWindow {
        // The line under the pointer and its fraction, click-through.
        id: guide
        readonly property var line: root.held ? root.held.line : null
        readonly property real at: line ? line.from + root.held.ratio * line.size : 0
        visible: !!line
        screen: root.screenOf
        anchors { left: true; right: true; top: true; bottom: true }
        exclusionMode: ExclusionMode.Ignore
        color: "transparent"
        mask: Region {}
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta-guide"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        Rectangle {
            visible: !!guide.line
            color: root.held && root.held.label ? root.accent : "#d4d4d8"
            x: !guide.line ? 0 : guide.line.vertical ? guide.at - 1 - guide.screen.x : guide.line.start - guide.screen.x
            y: !guide.line ? 0 : guide.line.vertical ? guide.line.start - guide.screen.y : guide.at - 1 - guide.screen.y
            width: !guide.line || guide.line.vertical ? 2 : guide.line.length
            height: !guide.line || !guide.line.vertical ? 2 : guide.line.length
            Rectangle {
                visible: !!root.held && root.held.label !== ""
                anchors.centerIn: parent; width: 40; height: 24; color: root.accent
                Text { anchors.centerIn: parent; text: root.held ? root.held.label : ""; color: "#0b0b0e"; font { pixelSize: 13; weight: Font.Bold } }
            }
        }
    }
    PanelWindow {
        // Chrome shows its "exit full screen" button when the pointer touches its first pixels.
        visible: root.windows.some(w => Logic.isChrome(w) && root.focused && w.workspace.id === root.focused.workspace.id)
        screen: root.screenOf
        anchors { left: true; right: true; top: true }
        implicitHeight: 4
        exclusionMode: ExclusionMode.Ignore
        color: "transparent"
        margins.left: panel.width
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta-shield"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
    }

    // ---- Right-click menu --------------------------------------------------------------
    function openMenu(item, source) { menuItem = item; menu.at = source.mapToItem(null, 0, 0).y; menu.visible = true }
    function menuActions(i) {
        if (!i) return []
        if (i.pin) return [["Back to the pinned page", () => pinHome(i.pin)], ["Side by side", () => { const t = pinTab(i.pin); if (t) join(currentItem(), items.find(x => x.id === t.id)) }], ["Rename", () => { renamePin = i.pin; pinName.text = i.pin.name; editing = true; pinName.forceActiveFocus() }], ["Move first", () => setting("reorder_pin", {pinId: i.pin.id, index: 0})], ["Unpin", () => setting("unpin", {pinId: i.pin.id})]]
        const side = i.view !== null ? [["Separate", () => separate(i)]] : i.active ? [] : [["Side by side", () => beside(i)]]
        if (i.kind === "window") return side.concat([["Close", () => close(i)]])
        return side.concat([["Pin", () => { pinWish = {tab: i.id}; pinWait.restart(); setting("pin_tab", {id: i.id}) }], ["Duplicate", () => send("duplicate_tab", {id: i.id})], [i.muted ? "Unmute" : "Mute", () => send("mute_tab", {id: i.id})]],
            i.paneActive || i.audible || i.discarded ? [] : [["Put to sleep", () => send("discard_tab", {id: i.id})]], [["Close", () => close(i)]])
    }
    PopupWindow {
        id: menu
        property real at: 0
        visible: false
        anchor { window: panel; rect.x: panel.width; rect.y: menu.at }
        implicitWidth: 170
        implicitHeight: Math.max(1, menuColumn.implicitHeight)
        color: "#17171b"
        Column {
            id: menuColumn
            width: parent.width
            Repeater {
                model: root.menuActions(root.menuItem)
                delegate: Line { required property var modelData; width: menuColumn.width; text: modelData[0]; onClicked: { menu.visible = false; modelData[1]() } }
            }
        }
    }
    // Clicking anywhere else ends typing in the bar, and the click still reaches its window.
    HyprlandFocusGrab {
        active: root.editing && !panel.taking; windows: [panel]
        onCleared: { if (!root.editing) return; groupName.text = ""; root.renamePin = null; root.clickedAway = true; root.endEdit(); root.clickedAway = false }
    }
    HyprlandFocusGrab { active: menu.visible; windows: [menu]; onCleared: menu.visible = false }
    PopupWindow {
        visible: !!root.renamePin
        anchor { window: panel; rect.x: 0; rect.y: 56 }
        implicitWidth: panel.width; implicitHeight: 28
        color: "#141418"
        Field { id: pinName; anchors.fill: parent; hint: "Pin name"; onAccepted: { root.setting("rename_pin", {pinId: root.renamePin.id, name: text}); root.renamePin = null; root.editing = false } Keys.onEscapePressed: { root.renamePin = null; root.editing = false } }
    }
}
