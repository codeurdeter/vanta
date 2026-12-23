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
    // Every open row, and those of the current space.
    property var all: []
    property var items: []
    property var status: ({})
    property var screens: []
    property string page: ""
    property string pendingPower: ""
    // Bottom of the bar: levels and state always there, every setting in one drawer.
    property bool drawer: false
    onDrawerChanged: { pendingPower = ""; if (drawer) { zoomList.running = true; if (personal) statusPoll.running = true } }
    function toggleDrawer() { endEdit(); if (!expanded) { expanded = true; drawer = true } else drawer = !drawer }
    property var pins: []
    property var workspaces: []
    property int barWidth: 240
    property int revision: -1
    property bool settingsLoaded: false
    property string query: ""
    property bool newTab: false
    property var menuItem: null
    // Set while a name is typed: {hint, done}
    property var naming: null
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
    readonly property var focused: blank ? null : Logic.focusedClient(windows)
    readonly property var activeTab: focused ? tabs.find(t => t.paneActive && chromeMap[t.windowId] === focused.address) : undefined
    // "Ouvrir": the list replaces the open rows while something is being chosen.
    property bool listing: false
    property int choice: 0
    property var used: ({})
    readonly property var usual: defaultApps()
    readonly property bool choosing: editing && page === "" && (query !== "" || listing)
    readonly property var installed: choosing && !clipping ? Logic.byUse(DesktopEntries.applications.values.filter(e => !e.noDisplay && e.command.length && e.id !== "footclient" && e.id !== "foot-server")
        .map(e => ({id: e.id, name: e.id === "foot" ? "Terminal" : e.name, generic: e.genericName, icon: appIcon(e), entry: e})), used, usual) : []
    readonly property var choices: !choosing ? [] : clipping ? Logic.clipRows(query, clips) : Logic.choices(query, all, installed, actions, query ? projects.concat(files.filter(f => !projects.some(p => p.path === f.path))) : [])
    onQueryChanged: { choice = 0; pendingPower = ""; if (query.length < 2 || clipping) files = []; else if (choosing) fileWait.restart() }
    onChoosingChanged: { choice = 0; if (choosing) projectList.running = true; else files = [] }

    // Projects are listed once when the list opens, files are looked up as the name is typed.
    property var projects: []
    property var files: []
    readonly property string finder: Quickshell.shellDir + "/find.sh"
    function lines(text) { return text.trim().split("\n").filter(Boolean).map(l => { try { return JSON.parse(l) } catch(e) { return null } }).filter(Boolean) }
    Process { id: projectList; command: [root.finder, "projects"]; stdout: StdioCollector { onStreamFinished: root.projects = root.lines(text) } }
    Process { id: fileList; property string words; command: [root.finder, "files", words]; stdout: StdioCollector { onStreamFinished: if (fileList.words === root.query) root.files = root.lines(text) } onExited: if (words !== root.query && root.query.length > 1 && root.choosing) fileWait.restart() }
    Timer { id: fileWait; interval: 90; onTriggered: if (!fileList.running) { fileList.words = root.query; fileList.running = true } }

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
        setting("count_app", {id: e.id})
        if (e.id === "google-chrome") return newPage()
        page = ""; endEdit()
        if (e.id === "foot") terminal([])
        else if (e.runInTerminal) terminal(e.command)
        else run(e.command)
    }
    // A new page, with the keyboard still in the field to type its address.
    function newPage() {
        page = ""
        if (!online) { endEdit(); return startChrome("") }
        createTab(""); listing = false; newTab = true; address.text = ""; query = ""; panel.holdKeyboard()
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
        const build = () => Logic.buildItems(tabs, pins.map(p => pinLinks.map[p.id]), windows, chromeMap, order)
        let next = build()
        order = next.map(i => i.key)
        // Rows that were there before a restart, or before a close that is being undone.
        let back = null
        if (waiting.length) {
            const r = Logic.recall(waiting, next, known)
            if (Object.keys(r.found).length) {
                waiting = r.left
                placed = Object.assign({}, placed, r.found)
                if (starting) { const n = k => placed[k] ? placed[k].n : 1e6; order = order.map((k, i) => [k, i]).sort((a, b) => n(a[0]) - n(b[0]) || a[1] - b[1]).map(e => e[0]) }
                else for (const k of Object.keys(r.found)) { order = Logic.moved(order, k, r.found[k].at); back = k }
                next = build()
            }
        }
        const homes = {}, seen = {}
        for (const i of next) { homes[i.key] = home(placed[i.key] && known[i.key] === undefined ? placed[i.key].home : homeOf[i.key]); if (!starting || placed[i.key]) seen[i.key] = true }
        if (!starting && online) for (const i of all) if (i.kind === "tab" && homes[i.key] === undefined) pageClosed(i)
        if (blank) for (const i of next) i.active = i.shown = false
        homeOf = homes; known = seen; all = next
        if (!starting) placed = {}
        follow()
        items = spaces.length < 2 ? all : all.filter(here)
        settleDetach()
        if (starting && !waiting.length && startEnd.interval !== 50) { startEnd.interval = 50; startEnd.restart() }
        remember.restart()
        if (back) { const item = all.find(i => i.key === back); if (item) open(item) }
    }

    // ---- Spaces: named groups of rows. Pins belong to all of them ------------------------
    property var spaces: []
    property string space: ""
    property var homeOf: ({})
    property var recent: []
    property string lastActive: ""
    // An empty space is on screen.
    property bool blank: false
    property string overSpace: ""
    onSpacesChanged: { if (!spaces.some(s => s.id === space)) space = spaces.length ? spaces[0].id : ""; refresh() }
    function home(id) { return id && spaces.some(s => s.id === id) ? id : space }
    function here(i) { return i.pinned && i.view === null || homeOf[i.key] === space || i.view !== null && all.some(o => o.view === i.view && !o.pinned && homeOf[o.key] === space) }
    // The space on screen is the one of the active page. While changing, late news about the old page are ignored.
    Timer { id: spaceHold; interval: 400; onTriggered: root.refresh() }
    function follow() {
        const now = all.find(i => i.active)
        if (!now || starting || spaceHold.running || now.key === lastActive) return
        const gone = lastActive !== "" && !all.some(i => i.key === lastActive)
        lastActive = now.key
        recent = [now.key].concat(recent.filter(k => k !== now.key && homeOf[k] !== undefined))
        if (spaces.length < 2 || now.pinned || homeOf[now.key] === space) return
        // The last page was closed and something of another space came up: stay here.
        if (gone && !blank) return Qt.callLater(goSpace, space, true)
        space = homeOf[now.key]
    }
    function goSpace(id, again) {
        if (id === space && !again && !blank) return
        page = ""; endEdit()
        space = id; spaceHold.restart()
        const mine = all.filter(i => !i.pinned && homeOf[i.key] === id), item = mine.find(i => i.key === recent.find(k => mine.some(m => m.key === k))) || mine[0]
        if (item) { open(item); lastActive = item.key; return }
        blank = true; dispatch(['hl.dsp.focus({workspace="emptynm"})'])
        refresh()
        if (!again) edit(true)
    }
    function nextSpace(by) { const n = spaces.length; if (n > 1) goSpace(spaces[(spaces.findIndex(s => s.id === space) + by + n) % n].id) }
    function setSpaces(list) { spaces = list.length > 1 ? list : []; setting("set_spaces", {spaces: spaces}) }
    function newSpace(item) {
        askName("Name of the new space", "", name => {
            const id = Date.now().toString(36), list = spaces.length ? spaces : [{id: "main", name: "Main"}]
            if (list.length >= 12) return
            setSpaces(list.concat([{id: id, name: name.slice(0, 24)}]))
            item ? moveToSpace(item, id) : goSpace(id)
        })
    }
    function renameSpace(s) { askName("Name of this space", s.name, name => setSpaces(spaces.map(o => o.id === s.id ? {id: s.id, name: name.slice(0, 24)} : o))) }
    // Nothing is closed: the pages go to the space before it.
    function removeSpace(s) {
        const at = spaces.findIndex(o => o.id === s.id), rest = spaces.filter(o => o.id !== s.id), to = rest[Math.max(0, at - 1)].id, homes = {}
        for (const k in homeOf) homes[k] = homeOf[k] === s.id ? to : homeOf[k]
        homeOf = homes
        if (space === s.id) space = to
        setSpaces(rest)
    }
    // Pages shown together move together.
    function moveToSpace(item, id) {
        const homes = Object.assign({}, homeOf), group = item.view === null ? [item] : all.filter(i => i.view === item.view)
        for (const i of group) homes[i.key] = id
        homeOf = homes
        if (group.some(i => i.active)) space = id
        refresh()
    }

    // ---- Undo a close -------------------------------------------------------------------
    property var closed: []
    Timer { id: closedEnd; interval: 8000; onTriggered: root.closed = [] }
    function pageClosed(i) {
        if (!i.url || /^chrome:\/\/new/i.test(i.url)) return
        const pin = pins.find(p => pinLinks.map[p.id] === i.id || pinGone[p.id] === i.id)
        closed = closed.concat([{kind: "tab", url: i.url, title: i.title, home: homeOf[i.key], at: Math.max(0, all.indexOf(i)), pin: pin ? pin.id : ""}]).slice(-10)
        closedEnd.restart()
    }
    property var pinGone: ({})
    function undoClose() {
        const c = closed[closed.length - 1]
        closed = closed.slice(0, -1)
        if (c) { waiting = waiting.concat([c]); undoEnd.restart(); if (c.pin) { pinWish = {pin: c.pin, known: tabs.map(t => t.id)}; pinWait.restart() } }
        send("undo_close")
    }
    Timer { id: undoEnd; interval: 5000; onTriggered: if (!root.starting) root.waiting = [] }

    // ---- Memory: rows, spaces and views come back after a restart --------------------------
    // waiting: remembered rows not seen yet; placed: those found again; known: rows with a settled place.
    property var waiting: []
    property var placed: ({})
    property var known: ({})
    property bool starting: false
    property bool closing: false
    property var pairs: []
    property var pairRatio
    property string wanted: ""
    readonly property string session: Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE")
    FileView { id: memory; path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/vanta/session.json"; blockLoading: true; atomicWrites: true; printErrors: false }
    Timer { id: remember; interval: 2000; onTriggered: root.keep() }
    function saved() { try { const m = JSON.parse(memory.text()); return Array.isArray(m.rows) ? m : null } catch(e) { return null } }
    function keep() {
        if (starting || closing || !settingsLoaded) return
        const gone = online ? [] : waiting
        const text = JSON.stringify({session: session, space: space, active: lastActive, rows: Logic.snapshot(all, homeOf, windows).concat(gone)})
        if (text !== memory.text()) memory.setText(text)
    }
    Component.onCompleted: {
        const m = saved()
        if (!m || !m.rows.length) return
        space = m.space || ""; waiting = m.rows; starting = true
        // Same session: the bar alone was restarted. New session: the applications are opened again.
        if (m.session === session) { wanted = ""; startEnd.interval = 6000 }
        else { wanted = m.active; startEnd.interval = 30000; m.session = session; memory.setText(JSON.stringify(m)); reopen.start() }
        startEnd.start()
    }
    Timer {
        id: reopen; interval: 1500
        onTriggered: {
            const done = {}
            for (const r of root.waiting.filter(r => r.kind === "window")) {
                if (/^foot(client)?$/.test(r.app)) { root.terminal([]); continue }
                const e = DesktopEntries.heuristicLookup(r.app)
                if (e && !done[e.id] && !Logic.isChrome({class: r.app})) { done[e.id] = true; root.run(e.command) }
            }
        }
    }
    // Chrome left: its rows wait for it, from the last calm state.
    onOnlineChanged: {
        if (!settingsLoaded) return
        if (online) { if (starting) { startEnd.interval = 25000; startEnd.restart() } return }
        const m = saved(), rows = m ? m.rows.filter(r => r.kind === "tab") : []
        if (starting || closing || !rows.length) return
        waiting = rows; wanted = ""; placed = {}; starting = true; startEnd.stop()
    }
    Timer {
        id: startEnd
        onTriggered: {
            // Still without Chrome: keep its rows for later.
            if (!root.online && root.waiting.some(r => r.kind === "tab") && interval !== 6000) { restart(); return }
            root.pairs = Logic.joins(root.placed)
            const last = Object.keys(root.placed).find(k => root.placed[k].key === root.wanted)
            root.wanted = last || ""
            root.starting = false; root.waiting = []
            root.refresh(); pairing.restart()
        }
    }
    // Views are built one pair after the other, then the page that was active comes back.
    Timer {
        id: pairing; interval: 250
        onTriggered: {
            if (root.detaching) return restart()
            if (root.pairRatio) root.dispatch(['hl.dsp.layout("mfact exact ' + root.pairRatio + '")'])
            root.pairRatio = undefined
            while (root.pairs.length) {
                const p = root.pairs[0], a = root.all.find(i => i.key === p.left), b = root.all.find(i => i.key === p.right)
                root.pairs = root.pairs.slice(1)
                if (!a || !b || a.view !== null && a.view === b.view) continue
                root.join(a, b); root.pairRatio = p.ratio; return restart()
            }
            const item = root.all.find(i => i.key === root.wanted)
            root.wanted = ""
            if (item) root.open(item)
        }
    }

    // ---- Names typed in the bar -----------------------------------------------------------
    function askName(hint, text, done) {
        if (!expanded) { expanded = true; foldBack = true }
        page = ""; listing = false; clipping = false; query = ""
        naming = {hint: hint, done: done}
        editing = true
        nameField.text = text; nameField.forceActiveFocus(); nameField.selectAll()
    }
    function open(item) {
        page = ""; endEdit()
        if (spaces.length > 1 && !item.pinned && homeOf[item.key] && homeOf[item.key] !== space) { space = homeOf[item.key]; spaceHold.restart() }
        blank = false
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
        join(now, last && items.find(i => i.address === last.address && !(i.pinned && i.view === null) && (i.kind === "window" || i.paneActive)) || Logic.neighbour(rows, now.key, 1))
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
    function orderAt(index) { const at = items[index], end = items[items.length - 1]; return at ? order.indexOf(at.key) : end ? order.indexOf(end.key) + 1 : order.length }
    function dragMove(y, over_) {
        dragY = y; overSpace = over_ || ""
        const at = (y + list.contentY) / rowHeight, i = Math.floor(at), over = items[i]
        const inside = over && over.key !== drag.key && at - i > .2 && at - i < .8 ? over.key : ""
        if (inside !== overKey) { overKey = inside; mergeKey = ""; inside ? hold.restart() : hold.stop() }
        dropIndex = Math.max(0, Math.min(items.length, Math.round(at)))
        edgeScroll.running = (y < 20 && list.contentY > 0) || (y > list.height - 20 && list.contentY < list.contentHeight - list.height)
    }
    function dragEnd() {
        const item = drag, target = items.find(i => i.key === mergeKey), index = dropIndex, rows = items, to = overSpace
        cancelDrag()
        if (to) return to === space ? refresh() : moveToSpace(item, to)
        if (target) {
            // Already together: nothing to merge.
            if (item.view === null || item.view !== target.view) join(target, item)
            return refresh()
        }
        order = Logic.moved(order, item.key, orderAt(index))
        // Leaving a side-by-side block by dropping outside of it.
        if (item.view !== null) {
            const block = rows.map((r, i) => r.view === item.view ? i : -1).filter(i => i >= 0)
            if (index < block[0] || index > block[block.length - 1] + 1) separate(item)
        }
        if (item.kind === "tab") setting("move_tab", {id: item.id, index: Logic.tabIndex(all, order, item)})
        refresh()
    }
    function cancelDrag() { drag = null; overSpace = ""; overKey = ""; mergeKey = ""; dropIndex = -1; hold.stop(); edgeScroll.stop() }
    Timer { id: hold; interval: 500; onTriggered: root.mergeKey = root.overKey }
    Timer {
        id: edgeScroll; interval: 16; repeat: true
        onTriggered: { list.contentY = Math.max(0, Math.min(list.contentHeight - list.height, list.contentY + (root.dragY < 20 ? -6 : 6))); root.dragMove(root.dragY, root.overSpace) }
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
                    if (JSON.stringify(spaces) !== JSON.stringify(s.settings.spaces || [])) spaces = s.settings.spaces || []
                    if (s.settings.clock) clockFormat = s.settings.clock.format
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
        const alone = tabs.find(t => t.paneActive && all.some(i => i.id === t.id && i.view === null))
        if (online && tabs.length && !alone) send("new_pane", url ? {url: url} : {})
        else send("create_tab", Object.assign(alone ? {windowId: activeTab && all.some(i => i.id === activeTab.id && i.view === null) ? activeTab.windowId : alone.windowId} : {}, url ? {url: url} : {}))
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
        if (changed) { pinGone = Object.assign({}, pinLinks.map); pinLinks.map = next }
        if (changed || JSON.stringify(ids) !== JSON.stringify(pinLinks.known)) { pinLinks.known = ids; pinLinks.keep() }
        // The icon is kept with the pin, to show it while the page is closed.
        for (const p of pins) { const t = !p.icon && tabs.find(t => t.id === next[p.id]); if (t && favicon(t.favIconUrl)) setting("pin_icon", {pinId: p.id, icon: t.favIconUrl}) }
    }
    function pinTab(pin) { return tabs.find(t => t.id === pinLinks.map[pin.id]) }
    function openPin(pin) {
        const t = pinTab(pin), item = t && all.find(i => i.id === t.id)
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
        page = ""; clipping = false; naming = null; newTab = fresh || !activeTab; listing = newTab; query = ""
        address.text = newTab ? "" : activeTab.url
        editing = true
        address.forceActiveFocus(); address.select(address.length, 0)
    }
    property bool clickedAway: false
    function endEdit() {
        const typing = editing
        editing = false; listing = false; clipping = false; query = ""; naming = null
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
        else if (row.kind === "file") { endEdit(); run([finder, "open", row.file.path, row.file.project ? "project" : "file"]) }
        else if (row.kind === "sum") { endEdit(); run(["wl-copy", "--", row.value]) }
        else newPage()
    }
    function submit() { if (clipping && !choices[choice]) return endEdit(); choosing && choices[choice] ? choose(choices[choice]) : goTo(Logic.toUrl(address.text)) }

    // Every command of the bar once: shown as a tile (short) or a line, and found by name in "Ouvrir".
    readonly property var actions: [
        // French words are kept as search aliases.
        {id: "wifi", tile: "Wi-Fi", text: "Wi-Fi", words: "network internet reseau connexion", glyph: "\uf1eb", on: !!status.network, run: () => show("wifi")},
        {id: "bluetooth", tile: "Bluetooth", text: "Bluetooth", words: "headphones device casque", glyph: "\uf025", run: () => show("bluetooth")},
        {id: "tailscale", tile: "Tailscale", text: "Tailscale", words: "vpn", glyph: "\uf6ff", on: !!status.ip, run: () => run(["tailscale", status.ip ? "down" : "up"])},
        {id: "drive", tile: "Drive", text: "Google Drive", words: "files cloud fichiers", glyph: "\uf0c2", on: !!status.drive, run: () => run(["systemctl", "--user", "restart", "rclone-drive.service"])},
        {id: "area", tile: "Area", text: "Capture an area", words: "screenshot zone", glyph: "\uf125", run: () => run(["vanta-shot", "area"])},
        {id: "screen", tile: "Screen", text: "Capture the screen", words: "screenshot ecran", glyph: "\uf030", run: () => run(["vanta-shot", "full"])},
        {id: "video", tile: recorder.running ? "Stop" : "Record", text: recorder.running ? "Stop recording" : "Record the screen", words: "video film", glyph: recorder.running ? "\uf04d" : "\uf03d", on: recorder.running, run: () => { recorder.running ? recorder.signal(2) : recorder.running = true }},
        {id: "lock", tile: "Lock", text: "Lock the screen", words: "verrouiller session", glyph: "\uf023", run: () => run(["vanta-lock"])},
        {id: "keys", tile: "Keys", text: "Keyboard shortcuts", words: "help raccourcis touches", glyph: "\uf11c", on: page === "keys", run: () => show("keys")},
        {id: "clock", tile: "Date", text: "Date and time", words: "clock seconds format heure horloge", glyph: "\uf017", run: () => show("clock")},
        {id: "space", tile: "New space", text: "New space", words: "group workspace espace groupe", glyph: "\uf5fd", run: () => newSpace(null)},
        {id: "gather", tile: "Gather", text: "Gather all tabs", words: "chrome window regrouper", glyph: "\uf066", run: () => send("merge_panes")},
        {id: "suspend", tile: "Sleep", text: "Sleep", words: "suspend veille", glyph: "\uf236", power: true},
        {id: "hibernate", tile: "Hibernate", text: "Hibernate", words: "hiberner", glyph: "\uf7a2", power: true},
        {id: "reboot", tile: "Restart", text: "Restart the computer", words: "reboot redemarrer", glyph: "\uf2f9", power: true},
        {id: "poweroff", tile: "Shut down", text: "Shut down the computer", words: "power off eteindre arreter", glyph: "\uf011", power: true},
        {id: "battery", text: "Battery", words: "power charge batterie", glyph: "\uf240", run: () => show("battery")},
        {id: "clipboard", text: "Clipboard", words: "copy paste history presse papiers coller", glyph: "\uf0ea", run: () => clipOpen()},
        {id: "reopen", text: "Reopen closed tab", words: "chrome undo rouvrir onglet annuler", glyph: "\uf2ea", run: () => undoClose()},
    ].concat(spaces.map(s => ({id: "space-" + s.id, text: s.name, words: "space espace", glyph: "\uf5fd", run: () => goSpace(s.id)}))).filter(a => personal || ["keys", "clock", "space", "gather", "reopen"].includes(a.id) || /^space-/.test(a.id))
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

    // ---- Date and time: one Qt format, written by hand or by a preset ---------------------
    property string clockFormat: "ddd d MMM HH:mm"
    function clockWrite(format) { return clock.date.toLocaleString(Qt.locale("en_US"), format) }
    readonly property string clockText: clockWrite(clockFormat)
    function setClock(format) { clockFormat = format; setting("set_clock", {format: format, names: []}) }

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
    // The page or the window that is playing.
    function openPlayer(p) {
        const title = p.trackTitle || "", chrome = /chrom/i.test(p.desktopEntry + p.identity)
        const item = chrome ? all.find(i => i.kind === "tab" && title && i.title.includes(title)) || all.find(i => i.audible) : all.find(i => i.kind === "window" && i.app.toLowerCase().includes((p.desktopEntry || p.identity).toLowerCase()))
        if (item) open(item); else if (p.canRaise) p.raise()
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
        order = Logic.shifted(rows, now.key, by).concat(order.filter(k => !rows.some(r => r.key === k)))
        if (now.kind === "tab") setting("move_tab", {id: now.id, index: Logic.tabIndex(all, order, now)})
        refresh()
    }
    function resizeStep(by) {
        const line = dividers.find(l => l.vertical)
        if (line) { resizePane(line, Logic.nextRatio((line.at - line.from) / line.size, by)); settled.restart() }
    }
    component Key: GlobalShortcut { appid: "vanta" }
    Key { name: "open"; onPressed: root.choosing && root.listing && !root.clipping ? root.endEdit() : root.edit(true) }
    // The Windows key alone, told on release: a short press opens the list, holding it shows the row numbers.
    property bool numbers: false
    property double heldSince: 0
    Timer { id: numbersWait; interval: 300; onTriggered: { root.numbers = true; numbersEnd.restart() } }
    Timer { id: numbersEnd; interval: 10000; onTriggered: root.numbers = false }
    Key { name: "hold"; onPressed: { root.heldSince = Date.now(); numbersWait.restart() } onReleased: { numbersWait.stop(); root.numbers = false } }
    Key { name: "super"; onReleased: { const short = Date.now() - root.heldSince < 300; numbersWait.stop(); root.numbers = false; if (short) root.choosing && root.listing && !root.clipping ? root.endEdit() : root.edit(true) } }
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
    Key { name: "undo"; onPressed: root.undoClose() }
    Key { name: "spacenext"; onPressed: root.nextSpace(1) }
    Key { name: "spaceprevious"; onPressed: root.nextSpace(-1) }
    Instantiator { model: 9; delegate: Key { required property int index; name: "row" + (index + 1); onPressed: { const i = root.rows[index]; if (i) root.open(i) } } }
    property var shortcuts: []
    // A page needs the room of the drawer.
    onPageChanged: { if (page !== "") drawer = false; if (page === "keys") hypr.ask("j/binds", text => { try { shortcuts = Logic.shortcuts(JSON.parse(text)) } catch(e) {} }) }

    property int brightness: -1
    Process {
        id: light; running: root.personal; command: ["brightnessctl", "-m", "-c", "backlight"]
        stdout: StdioCollector { onStreamFinished: { const f = text.trim().split(","); if (f.length < 5) return; root.brightness = parseInt(f[3]); lightFile.path = "/sys/class/backlight/" + f[0] + "/brightness" } }
    }
    Process { id: lightSet; running: root.brightness >= 0; stdinEnabled: true; command: ["sh", "-c", "while read -r v; do brightnessctl -q -c backlight set \"$v%\"; done"] }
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
    // The rows close one by one while the computer stops: what is remembered must not change any more.
    Timer { id: reallyClosing; interval: 60000; onTriggered: root.closing = false }
    function turnOff(action) { keep(); if (action === "reboot" || action === "poweroff") { closing = true; reallyClosing.restart() } run(action === "hibernate" ? ["vanta-hibernate"] : ["systemctl", action]) }
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var battery: UPower.displayDevice
    readonly property bool hasBattery: battery && battery.ready && battery.isLaptopBattery
    readonly property int charge: hasBattery ? Math.round(battery.percentage * 100) : 100
    readonly property bool unplugged: hasBattery && UPower.onBattery
    readonly property string powerState: Logic.batteryState(unplugged, hasBattery && battery.state === UPowerDeviceState.Charging ? "Charging" : "")
    property int warned: 100
    onChargeChanged: watchBattery()
    onUnpluggedChanged: watchBattery()
    function watchBattery() {
        if (!hasBattery) return
        const s = Logic.batteryStep(charge, unplugged, warned)
        warned = s.warned
        if (!unplugged) return lastMinute.stop()
        if (s.step === 15) run(["notify-send", "-a", "Battery", "Battery at " + charge + " %", Logic.duration(battery.timeToEmpty) ? Logic.duration(battery.timeToEmpty) + " left" : ""])
        else if (s.step) { run(["notify-send", "-a", "Battery", "-u", "critical", "Battery at " + charge + " %", "Everything is saved and the computer stops in one minute. Plug it in to go on."]); lastMinute.restart() }
    }
    Timer { id: lastMinute; interval: 60000; onTriggered: if (root.unplugged) root.run(["vanta-hibernate", "--or-sleep"]) }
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
            if (root.blank && /^activewindowv2>>[0-9a-f]+/.test(message)) { root.blank = false; root.activeMessage = "" }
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
                Field {
                    id: nameField
                    visible: !!root.naming; Layout.fillWidth: true; Layout.preferredHeight: 28
                    hint: root.naming ? root.naming.hint : ""
                    onAccepted: { const n = root.naming, t = text.trim(); root.endEdit(); if (n && t) n.done(t) }
                    Keys.onEscapePressed: root.endEdit()
                }
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf053"; enabled: !!root.activeTab; onClicked: root.send("go_back") }
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf054"; enabled: !!root.activeTab; onClicked: root.send("go_forward") }
                Glyph { visible: !root.editing; implicitWidth: 24; glyph: "\uf2f9"; enabled: !!root.activeTab; onClicked: root.send("reload") }
                Field {
                    id: address
                    visible: !root.naming
                    Layout.fillWidth: true
                    Layout.preferredHeight: root.editing ? Math.min(118, Math.max(28, contentHeight + 10)) : 28
                    wrapMode: TextInput.WrapAnywhere
                    hint: root.clipping ? "Clipboard" : root.editing ? "App, page, file, sum…" : root.activeTab ? Logic.shortUrl(root.activeTab.url) || "Go to…" : "Go to…"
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
                // Always at the same place: one click leaves, whatever was being done.
                Glyph { visible: root.editing && root.page === ""; Layout.alignment: Qt.AlignTop; implicitWidth: 28; size: 13; glyph: "\uf00d"; idle: "#c4c4cc"; onClicked: root.endEdit() }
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
                        onClicked: mouse => mouse.button === Qt.RightButton ? root.openMenu({pin: modelData}, pin) : root.openPin(modelData)
                        Icon { id: pinImage; anchors.centerIn: parent; width: 16; height: 16; sourceSize: Qt.size(32, 32); source: root.favicon(pin.tab && pin.tab.favIconUrl) || root.favicon(pin.modelData.icon); opacity: pin.on || pin.containsMouse ? 1 : pin.tab ? .85 : .4 }
                        Text { anchors.centerIn: parent; visible: pinImage.status !== Image.Ready; text: "\uf0ac"; color: pin.on || pin.containsMouse ? root.ink : root.dim; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 13 } }
                        Rectangle { visible: pin.on; width: parent.width; height: 2; anchors.bottom: parent.bottom; color: root.accent }
                    }
                }
            }

            // Spaces: only there once a second one exists. A row can be dropped on a name.
            RowLayout {
                id: spaceRow
                visible: root.spaces.length > 1 && root.page === "" && !root.choosing
                Layout.fillWidth: true; spacing: 0
                Repeater {
                    model: root.expanded ? root.spaces : root.spaces.filter(s => s.id === root.space)
                    delegate: Line {
                        id: spaceName
                        required property var modelData
                        readonly property bool current: modelData.id === root.space
                        Layout.fillWidth: true; Layout.preferredWidth: 1; centered: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        text: root.expanded ? modelData.name : modelData.name.slice(0, 2); on: current || root.overSpace === modelData.id
                        onClicked: mouse => mouse.button === Qt.RightButton ? root.openMenu({space: modelData}, spaceName) : root.expanded ? root.goSpace(modelData.id) : root.nextSpace(1)
                        onWheel: wheel => root.nextSpace(wheel.angleDelta.y > 0 ? -1 : 1)
                        Rectangle { visible: spaceName.current || root.overSpace === spaceName.modelData.id; width: parent.width; height: 2; anchors.bottom: parent.bottom; color: root.overSpace === spaceName.modelData.id ? "#8b8b94" : root.accent }
                    }
                }
            }

            Line { visible: root.expanded && root.page === "" && !root.choosing; Layout.fillWidth: true; glyph: "\u002b"; text: "Open"; onClicked: root.edit(true) }
            Glyph { visible: !root.expanded; Layout.fillWidth: true; glyph: "\u002b"; onClicked: root.edit(true) }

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
                    readonly property bool numbered: root.numbers && index < 9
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
                        if (root.drag) { const p = mapToItem(spaceRow, mouse.x, mouse.y); root.dragMove(mapToItem(list, 0, mouse.y).y, spaceRow.visible && p.y >= 0 && p.y < spaceRow.height && p.x >= 0 && p.x < spaceRow.width ? root.spaces[Math.floor(p.x / spaceRow.width * root.spaces.length)].id : "") }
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
                    Icon { id: face; x: 8; width: 16; height: 16; anchors.verticalCenter: parent.verticalCenter; sourceSize: Qt.size(32, 32); source: row.picture; asynchronous: true; visible: !row.numbered; opacity: row.modelData.discarded ? .4 : 1 }
                    Text {
                        visible: face.status !== Image.Ready && !row.numbered
                        x: 8; width: 16; height: parent.height
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                        text: "\uf0ac"; color: "#55555e"
                        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 }
                    }
                    Text { visible: row.numbered; x: 8; width: 16; height: parent.height; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.index + 1; color: "#ffffff"; font { pixelSize: 13; weight: Font.Bold } }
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
                Rectangle { visible: !!root.drag && root.mergeKey === "" && root.overSpace === ""; width: parent.width; height: 2; color: root.accent; y: Math.min(parent.height - 2, Math.max(0, root.dropIndex * root.rowHeight - list.contentY - 1)); z: 5 }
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
                // The empty part of the list leaves it.
                MouseArea { z: -1; anchors.fill: parent; acceptedButtons: Qt.LeftButton | Qt.RightButton; onClicked: root.endEdit() }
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
                    glyph: picture ? "" : modelData.action ? modelData.action.glyph : modelData.kind === "clip" ? (modelData.clip.image ? "" : "\uf0ea") : modelData.kind === "clear" ? "\uf1f8" : modelData.kind === "new" ? "\u002b" : modelData.kind === "file" ? (modelData.file.project ? "\uf121" : "\uf15b") : modelData.kind === "sum" ? "\uf1ec" : modelData.kind === "web" && modelData.text.startsWith("Search") ? "\uf002" : "\uf0ac"
                    value: item ? (root.spaces.length > 1 && !item.pinned && (root.spaces.find(s => s.id === root.homeOf[item.key]) || {}).name || "open") : modelData.file ? modelData.file.place.split("/").pop() : modelData.kind === "sum" ? "copy" : ready === null ? "" : ready ? "ready" : "stopped"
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

            // Pages that only exist while they are looked at
            Loader {
                active: root.expanded && ["wifi", "bluetooth", "battery", "clock"].includes(root.page); visible: active
                Layout.fillHeight: true; Layout.fillWidth: true
                sourceComponent: root.page === "wifi" ? wifiPage : root.page === "bluetooth" ? bluetoothPage : root.page === "clock" ? clockPage : batteryPage
                Component { id: wifiPage; Wifi { onBack: root.page = ""; onTyping: on => root.editing = on; onMenu: (actions, source) => root.openMenu({actions: actions}, source); onAdvanced: { root.page = ""; root.terminal(["-T", "Wi-Fi", "nmtui"]) } } }
                Component { id: bluetoothPage; Devices { onBack: root.page = ""; onMenu: (actions, source) => root.openMenu({actions: actions}, source); onAdvanced: { root.page = ""; root.run(["blueman-manager"]) } } }
                Component { id: clockPage; Dates { format: root.clockFormat; write: root.clockWrite; onBack: { root.page = ""; root.endEdit() } onTyping: on => root.editing = on; onChosen: format => root.setClock(format) } }
                Component { id: batteryPage; Power { battery: root.battery; unplugged: root.unplugged; onBack: root.page = "" } }
            }
            // Every notification that was not removed
            RowLayout {
                visible: root.page === "notes"; Layout.fillWidth: true; spacing: 0
                Line { Layout.fillWidth: true; glyph: "\uf053"; text: root.notes.length ? "Notifications" : "No notifications"; onClicked: root.page = "" }
                Glyph { glyph: root.quiet ? "\uf1f6" : "\uf0f3"; on: root.quiet; onClicked: root.quiet = !root.quiet }
                Glyph { glyph: "\uf1f8"; enabled: root.notes.length > 0; onClicked: { root.notes.slice().forEach(n => n.dismiss()); root.page = "" } }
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

                    RowLayout {
                        Layout.fillWidth: true; spacing: 0
                        Line { Layout.fillWidth: true; Layout.preferredWidth: 1; glyph: "\uf0ac"; text: "Chrome"; on: root.online; value: root.online ? "" : "start"; onClicked: if (!root.online) root.startChrome("") }
                        Line { visible: root.personal; Layout.fillWidth: true; Layout.preferredWidth: 1; glyph: "\uf120"; text: "Terminal"; on: root.terminalReady; value: root.terminalReady ? "" : "start"; onClicked: if (!root.terminalReady) { terminalPoll.restart = true; terminalPoll.running = true } }
                    }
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
                    Loader { active: root.personal && root.drawer; visible: active; Layout.fillWidth: true; sourceComponent: Sound {} }
                    Caption { text: "Night light" }
                    Level { Layout.fillWidth: true; implicitHeight: 20; glyph: "\uf186"; unit: " K"; from: 2000; to: 6500; value: root.kelvin; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); onSettled: v => root.night(v > 6400 ? 6500 : Math.round(v / 100) * 100) }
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

                    Modes { visible: root.personal; Layout.topMargin: 4 }

                    GridLayout {
                        Layout.fillWidth: true; Layout.bottomMargin: 4
                        columns: 4; rowSpacing: 0; columnSpacing: 0; uniformCellWidths: true
                        Repeater {
                            model: root.actions.filter(a => a.tile)
                            delegate: Tile {
                                required property var modelData
                                readonly property bool asked: !!modelData.power && root.pendingPower === modelData.id
                                Layout.fillWidth: true
                                glyph: modelData.glyph; on: !!modelData.on
                                warn: asked; text: asked ? "Sure?" : modelData.tile
                                onClicked: root.act(modelData)
                            }
                        }
                    }
                }
            }
            // A page was closed: one click brings it back.
            Line {
                visible: root.expanded && root.closed.length > 0; Layout.fillWidth: true; implicitHeight: 26
                glyph: "\uf2ea"; text: root.closed.length ? root.closed[root.closed.length - 1].title : ""; value: "undo"
                onClicked: root.undoClose()
                Rectangle { z: -1; anchors.fill: parent; color: "#17171c" }
            }
            Loader {
                active: root.personal; visible: root.expanded && !!item && item.visible; Layout.fillWidth: true
                sourceComponent: Media { onOpened: player => root.openPlayer(player) }
            }
            // Always there: brightness and sound
            ColumnLayout {
                visible: root.expanded && root.personal
                Layout.fillWidth: true; spacing: 1
                Level { visible: root.brightness >= 0; Layout.fillWidth: true; implicitHeight: 18; glyph: root.kelvin === 6500 ? "\uf185" : "\uf186"; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); from: 1; value: Math.max(1, root.brightness); onPicked: v => lightSet.write(v + "\n") }
                Level {
                    readonly property var audio: root.sink ? root.sink.audio : null
                    visible: !!audio; Layout.fillWidth: true; implicitHeight: 18
                    glyph: audio && audio.muted ? "\uf026" : "\uf028"; off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
                    onTapped: audio.muted = !audio.muted
                    onPicked: v => { audio.muted = false; audio.volume = v / 100 }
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
                    color: dateHit.containsMouse || root.page === "clock" ? "#ffffff" : root.ink; font { pixelSize: root.expanded ? 12 : 10; features: ({tnum: 1}) }
                    MouseArea { id: dateHit; anchors.fill: parent; hoverEnabled: true; onClicked: root.show("clock") }
                }
                MouseArea {
                    id: charge
                    readonly property int contentWidth: chargeRow.implicitWidth
                    readonly property color ink: root.page === "battery" || containsMouse || root.unplugged && root.charge <= 15 ? "#ffffff" : "#8b8b94"
                    visible: root.hasBattery; hoverEnabled: true
                    Layout.preferredHeight: root.expanded ? 24 : 18; Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: contentWidth + 10
                    onClicked: root.show("battery")
                    Row {
                        id: chargeRow
                        anchors { verticalCenter: parent.verticalCenter; right: foot.tall ? parent.right : undefined; rightMargin: 8; horizontalCenter: foot.tall ? undefined : parent.horizontalCenter }
                        spacing: 4
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            visible: root.expanded || root.powerState !== "battery"
                            text: root.powerState === "held" ? "\uf1e6" : root.powerState === "charging" ? "\uf0e7" : ["\uf244", "\uf243", "\uf242", "\uf241", "\uf240"][Math.max(0, Math.min(4, Math.round(root.charge / 25)))]
                            color: root.powerState === "held" ? "#d4d4da" : charge.ink; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 11 }
                        }
                        // Held at its limit, the plug alone says it all.
                        Text { anchors.verticalCenter: parent.verticalCenter; visible: root.powerState !== "held"; text: root.charge + (root.expanded ? " %" : ""); color: charge.ink; font { pixelSize: root.expanded ? 12 : 10; features: ({tnum: 1}) } }
                    }
                }
                Item { visible: root.expanded && !foot.tall; Layout.fillWidth: true; Layout.columnSpan: root.hasBattery ? 1 : 2; implicitHeight: 26 }
                Glyph {
                    id: bell
                    visible: root.expanded ? root.notes.length > 0 || root.quiet || root.page === "notes" : root.notes.length > 0
                    Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26
                    glyph: root.quiet ? "\uf1f6" : "\uf0f3"; badge: root.notes.length || ""; on: root.page === "notes"; onClicked: root.show("notes")
                }
                Glyph { visible: root.expanded && root.personal; Layout.fillWidth: foot.tall; implicitWidth: 26; glyph: "\uf0ea"; on: root.clipping; onClicked: root.clipOpen() }
                // Unfolded, the brightness icon is the switch.
                Glyph { id: moon; visible: !root.expanded || !root.personal || root.brightness < 0; Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: "\uf186"; on: root.kelvin !== 6500; onClicked: root.night(root.kelvin === 6500 ? 3000 : 6500) }
                Glyph { Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: root.drawer && root.expanded ? "\uf078" : "\uf077"; on: root.drawer && root.expanded; onClicked: root.toggleDrawer() }
                Glyph { Layout.fillWidth: !root.expanded || foot.tall; implicitWidth: 26; glyph: root.expanded ? "\uf100" : "\uf101"; onClicked: root.toggle() }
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
        if (i.actions) return i.actions
        if (i.space) return [["Rename", () => renameSpace(i.space)], ["New space", () => newSpace(null)], ["Remove, keep its pages", () => removeSpace(i.space)]]
        if (i.pin) return [["Back to the pinned page", () => pinHome(i.pin)], ["Side by side", () => { const t = pinTab(i.pin); if (t) join(currentItem(), all.find(x => x.id === t.id)) }], ["Rename", () => askName("Name of the pin", i.pin.name, name => setting("rename_pin", {pinId: i.pin.id, name: name}))], ["Move first", () => setting("reorder_pin", {pinId: i.pin.id, index: 0})], ["Unpin", () => setting("unpin", {pinId: i.pin.id})]]
        const side = i.view !== null ? [["Separate", () => separate(i)]] : i.active ? [] : [["Side by side", () => beside(i)]]
        const spaced = spaces.filter(s => s.id !== homeOf[i.key]).map(s => ["Move to " + s.name, () => moveToSpace(i, s.id)]).concat([["Move to a new space", () => newSpace(i)]])
        if (i.kind === "window") return side.concat(spaced, [["Close", () => close(i)]])
        return side.concat(spaced, [["Pin", () => { pinWish = {tab: i.id}; pinWait.restart(); setting("pin_tab", {id: i.id}) }], ["Duplicate", () => send("duplicate_tab", {id: i.id})], [i.muted ? "Unmute" : "Mute", () => send("mute_tab", {id: i.id})]],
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
        onCleared: { if (!root.editing) return; root.clickedAway = true; root.endEdit(); root.clickedAway = false }
    }
    HyprlandFocusGrab { active: menu.visible; windows: [menu]; onCleared: menu.visible = false }
}
