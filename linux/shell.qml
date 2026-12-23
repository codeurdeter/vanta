import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Services.Mpris
import Quickshell.Services.Notifications
import Quickshell.Services.Pipewire
import Quickshell.Services.SystemTray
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
    property var popups: []
    property var windows: []
    property var chromeMap: ({})
    property var order: []
    // Every open row, and those of the current space.
    property var all: []
    property var items: []
    // Rows really drawn: an empty place is only a number in memory, seen while it is on screen.
    readonly property var listed: items.filter(i => i.kind !== "gap" || blank && i.key === gapAt)
    // Pages floating above the others, shown apart.
    property var floats: []
    property var status: ({})
    property var screens: []
    property string page: ""
    property string pendingPower: ""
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
    // Pointer position once the row has left the bar: it will float there.
    property var dragOut: null
    // Below the list: at the bottom of the bar.
    property bool overLow: false
    // Rows are text only; pictures are for the folded bar, where there is no text. (true shows both)
    property bool rowIcons: false
    readonly property bool pictured: rowIcons || !expanded
    // One line of background below each row tells where it ends.
    readonly property real rowHeight: Px.at(32)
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
    readonly property bool talking: choosing && talkShown && !!talk
    readonly property var installed: choosing ? Logic.byUse(DesktopEntries.applications.values.filter(e => !e.noDisplay && e.command.length && e.id !== "footclient" && e.id !== "foot-server")
        .map(e => ({id: e.id, name: e.id === "foot" ? "Terminal" : e.name, generic: e.genericName, icon: appIcon(e), entry: e})), used, usual) : []
    readonly property var choices: !choosing ? [] : Logic.choices(query, all.filter(i => i.kind !== "gap"), installed, actions, query ? projects.concat(files.filter(f => !projects.some(p => p.path === f.path))) : [], {sites: past.sites, pages: past.pages, hints: proposals, ask: personal, talk: talk ? talk.turns[talk.turns.length - 1].question : ""})
    onQueryChanged: { choice = 0; pendingPower = ""; if (query.length < 2) { files = []; proposals = [] } else if (choosing) { fileWait.restart(); if (personal) proposeWait.restart() } }
    // With the address of the page in the field, nothing is marked: Enter keeps that address.
    onChoosingChanged: { choice = newTab ? 0 : -1; if (choosing) { projectList.running = true; if (personal) pastRead.running = true } else { files = []; proposals = [] } }

    // Visited pages are read from Chrome's own file each time the list opens, and searched here.
    property var past: ({sites: [], pages: []})
    Process { id: pastRead; command: ["python3", Quickshell.shellDir + "/history.py"]; stdout: StdioCollector { onStreamFinished: { try { root.past = JSON.parse(text) } catch(e) {} } } }
    // What is typed is sent to Google for its proposals, as Chrome does; not sums, addresses or file names.
    property var proposals: []
    readonly property string proposer: Quickshell.env("VANTA_SUGGEST_URL") || "https://suggestqueries.google.com/complete/search?client=chrome&q="
    Timer {
        id: proposeWait; interval: 70
        onTriggered: {
            const q = root.query
            if (!root.choosing || q.length < 2 || q.length > 100 || /^[~\/]|:\/\//.test(q) || Logic.sum(q) !== null || !Logic.toUrl(q).startsWith("https://www.google.com/search?q=")) { root.proposals = []; return }
            const x = new XMLHttpRequest()
            x.open("GET", root.proposer + encodeURIComponent(q))
            x.onreadystatechange = () => { if (x.readyState === XMLHttpRequest.DONE && root.choosing && root.query === q) root.proposals = x.status === 200 ? Logic.hints(x.responseText) : [] }
            x.send()
        }
    }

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
    // The bar has a higher priority than the programs it opens.
    readonly property var plain: Quickshell.env("VANTA_NICE") ? ["nice", "-n", Quickshell.env("VANTA_NICE")] : []
    function run(args) { Quickshell.execDetached(plain.concat(["env", "-u", "VANTA_UI_TOKEN", "-u", "VANTA_NICE"], args)) }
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
        // Among the applications, not in the session of the desktop, which comes first on the processor.
        else run((personal ? ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--"] : []).concat(e.command))
    }
    // A new page, with the keyboard still in the field to type its address.
    function newPage() {
        page = ""
        if (!online) { endEdit(); return startChrome("") }
        asked = {known: tabs.map(t => t.id), url: ""}; askedEnd.restart()
        const alone = homeTab(), at = alone ? chromeMap[alone.windowId] : ""
        createTab("")
        if (!valid(at)) { typeNext = true; opening = asked.known; openingEnd.restart() }
        else if (focused && focused.address === at) typeAddress()
        else { blank = false; hypr.ask("eval hl.dispatch(" + focusCall(at) + ")", typeAddress); expect({kind: "window", address: at}) }
    }
    property bool typeNext: false
    function typeAddress() { editing = true; address.forceActiveFocus(); listing = false; newTab = true; address.text = ""; query = ""; panel.holdKeyboard()
    }
    Timer { id: typeLater; interval: 60; onTriggered: root.typeAddress() }
    function valid(address) { return /^0x[0-9a-f]+$/i.test(address || "") }
    Hypr { id: hypr }
    function dispatch(calls) { hypr.ask("eval " + calls.map(c => "hl.dispatch(" + c + ")").join(" ")) }
    function focusCall(address) { return 'hl.dsp.focus({window="address:' + address + '"})' }
    function moveCall(address, view, follow) { return 'hl.dsp.window.move({workspace=' + view + ',window="address:' + address + '",follow=' + follow + '})' }

    // ---- What is on screen -------------------------------------------------------------
    function refresh() {
        chromeMap = Logic.mapWindows(tabs, windows, chromeMap)
        if (drag) return
        fillAsked()
        const build = () => Logic.buildItems(tabs, windows, chromeMap, order)
        let next = build()
        order = next.map(i => i.key)
        // Rows that were there before a restart, or before a close that is being undone.
        let back = null
        if (waiting.length) {
            const r = Logic.recall(waiting, next, known)
            if (Object.keys(r.found).length) {
                waiting = r.left
                for (const k of Object.keys(r.found)) if (r.found[k].deck) decks = Object.assign({}, decks, {[k]: true})
                placed = Object.assign({}, placed, r.found)
                if (starting) { const n = k => placed[k] ? placed[k].n : 1e6; order = order.map((k, i) => [k, i]).sort((a, b) => n(a[0]) - n(b[0]) || a[1] - b[1]).map(e => e[0]) }
                else for (const k of Object.keys(r.found)) { order = Logic.moved(order, k, r.found[k].at); if (r.found[k].low) Qt.callLater(low => lowPut(all.find(i => i.key === k), low), r.found[k].low); else if (!r.found[k].pin) back = k }
                next = build()
            }
        }
        // What opens while an empty place is on screen takes that place.
        const arrived = gapAt && !starting ? next.find(i => i.kind !== "gap" && !i.hover && known[i.key] === undefined) : null
        if (arrived) { const g = gapAt; gapAt = ""; order = order.filter(k => k !== arrived.key).map(k => k === g ? arrived.key : k); next = build() }
        // Pinned: an ordinary row that cannot be closed.
        for (const i of next) { i.locked = !!locked[i.key] || !!(placed[i.key] && placed[i.key].pin); i.low = !!low && i.key === low.key ? Math.max(1, Math.round(lowHeight)) : 0; i.deck = !!decks[i.key] }
        // (a page that comes back has no address at first: it is recognised a moment later)
        const homes = {}, seen = {}
        for (const i of next) { homes[i.key] = home(placed[i.key] && known[i.key] === undefined ? placed[i.key].home : homeOf[i.key]); if ((!starting || placed[i.key]) && !(waiting.length && i.kind === "tab" && !i.url)) seen[i.key] = true }
        if (!starting && !closing && online) for (const i of all) if (i.kind === "tab" && homes[i.key] === undefined) pageClosed(i)
        if (blank) for (const i of next) if (!i.low) i.active = i.shown = false
        homeOf = homes; known = seen; all = next
        const pins = {}; for (const i of next) if (i.locked) pins[i.key] = true
        locked = pins
        if (!starting) placed = {}
        follow()
        let mine = all.filter(i => i.kept || spaces.length < 2 || here(i))
        const spare = Logic.trailing(mine, gapAt)
        if (spare.length) { order = order.filter(k => !spare.includes(k)); mine = mine.slice(0, -spare.length); all = all.filter(i => !spare.includes(i.key)) }
        mine.forEach((i, n) => i.place = n)
        items = mine
        floats = all.filter(i => i.hover && (i.kept || spaces.length < 2 || here(i)))
        settleDetach(); lowFollow()
        if (starting && !waiting.length && startEnd.interval !== 50) { startEnd.interval = 50; startEnd.restart() }
        note()
        // A page asked for here is shown by the bar itself, whatever Chrome manages to focus.
        const asked = opening ? all.find(i => i.kind === "tab" && !opening.includes(i.id)) : null
        if (asked && valid(asked.address)) { opening = null; if (!asked.active) back = asked.key }
        if (back) { const item = all.find(i => i.key === back); if (item) open(item) }
        if (typeNext && !opening) { typeNext = false; typeLater.restart() }
    }

    // ---- Empty places -------------------------------------------------------------------
    // Super+3 with fewer rows makes a third place; it goes away again if nothing is opened there.
    property string gapAt: ""
    property int gapCount: 0
    function pad(index) { return Logic.padded(items.map(i => i.key), index, () => "gap" + Date.now().toString(36) + "-" + gapCount++) }
    function goPlace(index) {
        if (items[index]) return open(items[index])
        // Too early: the rows are not known yet.
        if (starting && !items.length) return
        const keys = pad(index)
        order = keys.concat(order.filter(k => !keys.includes(k)))
        openGap(keys[index])
    }
    function openGap(key) {
        page = ""; endEdit()
        gapAt = key
        if (!blank) { blank = true; dispatch(['hl.dsp.focus({workspace="emptynm"})']) }
        refresh(); edit(true)
    }
    function removeGap(key) {
        order = order.filter(k => k !== key)
        const back = gapAt === key ? lastItem() : null
        if (gapAt === key) gapAt = ""
        back ? open(back) : refresh()
    }

    // ---- Spaces: named groups of rows ------------------------
    property var spaces: []
    property string space: ""
    property var homeOf: ({})
    property var recent: []
    property string lastActive: ""
    // An empty space is on screen.
    property bool blank: false
    property string overSpace: ""
    onSpacesChanged: { if (!spaces.some(s => s.id === space)) space = spaces.length ? spaces[0].id : ""; refresh() }
    // (their list arrives a moment after the rows)
    function home(id) { return id && (!settingsLoaded || spaces.some(s => s.id === id)) ? id : space }
    function here(i) { return homeOf[i.key] === space || i.view !== null && all.some(o => o.view === i.view && homeOf[o.key] === space) }
    // The space on screen is the one of the active page. While changing, late news about the old page are ignored.
    Timer { id: spaceHold; interval: 400; onTriggered: root.refresh() }
    function follow() {
        const now = all.find(i => i.active)
        if (!now || starting || spaceHold.running || now.key === lastActive) return
        const gone = lastActive !== "" && !all.some(i => i.key === lastActive)
        lastActive = now.key
        // The last page was closed and something of another space came up: stay here.
        if (now.hover) { lastFloat = now.key; return }
        if (now.low) return
        const away = spaces.length > 1 && homeOf[now.key] !== space
        if (away && gone && !blank) return Qt.callLater(goSpace, space, true)
        recent = [now.key].concat(recent.filter(k => k !== now.key && homeOf[k] !== undefined))
        if (!away) return
        space = homeOf[now.key]
    }
    function goSpace(id, again) {
        if (id === space && !again && !blank) return
        gapAt = ""
        page = ""; endEdit()
        space = id; spaceHold.restart()
        const mine = all.filter(i => !i.hover && !i.low && i.kind !== "gap" && homeOf[i.key] === id), item = mine.find(i => i.key === recent.find(k => mine.some(m => m.key === k))) || mine[0]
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

    // ---- Pinned pages -------------------------------------------------------------------
    // The same rows as the others, without a cross: closing one only leaves it, and it is opened
    // again if its page disappears.
    property var locked: ({})
    property var oldPins: []
    function setPin(item, on) {
        const l = Object.assign({}, locked)
        if (on) l[item.key] = true; else delete l[item.key]
        locked = l
        // A new pin joins the others at the top.
        if (on) { const keys = items.map(i => i.key).filter(k => k !== item.key), last = items.filter(i => i.locked && i.key !== item.key).length; keys.splice(last, 0, item.key); order = keys.concat(order.filter(k => !keys.includes(k))) }
        refresh()
    }
    function leave() { const now = currentItem(), to = now && lastItem(now.key); if (to) open(to) }
    // Once: a page that is still there, or that was just asked for, is not opened again (a second browser that answers
    // in place of the first one made it come back without end).
    property var brought: ({})
    function bringBack(row) {
        if (tabs.some(t => t.url === row.url) || Date.now() - (brought[row.url] || 0) < 15000) return
        brought[row.url] = Date.now()
        waiting = waiting.concat([row]); undoEnd.restart(); send("create_tab", {url: row.url, quiet: true})
    }
    // Pins of the earlier versions become ordinary pinned rows, once.
    Timer {
        interval: 1500; repeat: true; running: root.online && !root.starting && root.oldPins.length > 0
        onTriggered: {
            const p = root.oldPins[0], host = u => (/^https?:\/\/([^\/?#]+)/i.exec(u || "") || [])[1]
            const item = root.all.find(i => i.kind === "tab" && !i.locked && i.url === p.url) || root.all.find(i => i.kind === "tab" && !i.locked && host(i.url) === host(p.url))
            if (item) root.setPin(item, true); else root.bringBack({kind: "tab", url: p.url, title: p.name, home: root.space, at: 0, pin: true})
            root.oldPins = root.oldPins.slice(1); root.setting("unpin", {pinId: p.id})
        }
    }

    // ---- Undo a close -------------------------------------------------------------------
    property var closed: []
    Timer { id: closedEnd; interval: 8000; onTriggered: root.closed = [] }
    function pageClosed(i) {
        const row = {kind: "tab", url: i.url, title: i.title, home: homeOf[i.key], at: Math.max(0, all.indexOf(i)), pin: i.locked}
        if (i.locked) return Qt.callLater(bringBack, row)
        if (!i.url || /^chrome:\/\/new/i.test(i.url)) return
        closed = closed.concat([row]).slice(-10)
        closedEnd.restart()
    }
    function undoClose() {
        const c = closed[closed.length - 1]
        closed = closed.slice(0, -1)
        if (c) { waiting = waiting.concat([c]); undoEnd.restart() }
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
    property var refloat: []
    property string wanted: ""
    readonly property string session: Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE")
    FileView { id: memory; path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/vanta/session.json"; blockLoading: true; atomicWrites: true; printErrors: false }
    // Written two seconds after the last real change; titles, which may move all the time, do not count.
    property string pending: ""
    Timer { id: remember; interval: 2000; onTriggered: root.keep() }
    function note() {
        if (starting || closing || !settingsLoaded) return
        const text = JSON.stringify({session: session, space: space, active: lastActive, rows: Logic.snapshot(all, homeOf, windows).concat(online ? [] : waiting)})
        if (text !== pending) { pending = text; remember.restart() }
    }
    function saved() { try { const m = JSON.parse(memory.text()); return Array.isArray(m.rows) ? m : null } catch(e) { return null } }
    function keep() { if (pending && !starting && !closing && pending !== memory.text()) memory.setText(pending) }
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
    // Chrome left: its rows wait for it, from the last calm state. Restarted by us, it is back at once.
    property bool soon: false
    onOnlineChanged: {
        if (!settingsLoaded) return
        if (online) { if (starting) { startEnd.interval = soon ? 4000 : 25000; soon = false; startEnd.restart() } return }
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
            root.refloat = Object.keys(root.placed).filter(k => root.placed[k].hover).map(k => ({key: k, box: root.placed[k].hover, kept: !!root.placed[k].kept}))
            const down = Object.keys(root.placed).find(k => root.placed[k].low)
            root.relow = down ? {key: down, height: root.placed[down].low} : null
            const last = Object.keys(root.placed).find(k => root.placed[k].key === root.wanted)
            root.wanted = last || ""
            const lost = root.waiting.filter(r => (r.pin || r.low) && r.kind === "tab")
            root.starting = false; root.waiting = []
            root.refresh(); pairing.restart()
            for (const r of lost) root.bringBack({kind: "tab", url: r.url, title: "", home: r.home, at: r.n, pin: !!r.pin, low: r.low})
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
            while (root.refloat.length) {
                const f = root.refloat[0], page = root.all.find(i => i.key === f.key)
                root.refloat = root.refloat.slice(1)
                if (page && !page.hover) { root.floatOut(page, null, f.box, f.kept); return restart() }
            }
            if (root.relow) { const l = root.relow, page = root.all.find(i => i.key === l.key); root.relow = null; if (page && !page.hover) { root.lowPut(page, l.height); return restart() } }
            const item = root.all.find(i => i.key === root.wanted && !i.hover)
            root.wanted = ""
            if (item) root.open(item)
        }
    }

    // ---- Names typed in the bar -----------------------------------------------------------
    function askName(hint, text, done) {
        if (!expanded) { expanded = true; foldBack = true }
        page = ""; listing = false; query = ""
        naming = {hint: hint, done: done}
        editing = true
        nameField.text = text; nameField.forceActiveFocus(); nameField.selectAll()
    }
    function open(item) {
        if (item.hover) return showFloat(item)
        if (item.kind === "gap") return openGap(item.key)
        page = ""; endEdit()
        // The page at the bottom is already on the screen: only the keyboard goes to it.
        if (item.low) { if (!expanded) toggle(); if (valid(item.address)) { dispatch([focusCall(item.address)]); expect(item) } return }
        gapAt = ""
        if (spaces.length > 1 && homeOf[item.key] && homeOf[item.key] !== space) { space = homeOf[item.key]; spaceHold.restart() }
        blank = false
        // The compositor changes the view at once. Chrome is told only when its page changes, and
        // never asks for the focus: that request could arrive after a later choice.
        if (valid(item.address)) dispatch([focusCall(item.address)])
        if (item.kind === "tab" && !(item.paneActive && valid(item.address))) send("activate_tab", {id: item.id, quick: valid(item.address)})
        expect(item)
        for (const f of floats) if (f.shown && !f.kept) putAway(f.address)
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
        if (item.kind === "gap") return removeGap(item.key)
        if (item.locked) return item.active ? leave() : undefined
        if (item.kind === "tab" && online) send("close_tab", {id: item.id})
        else if (valid(item.address)) dispatch(['hl.dsp.window.close({window="address:' + item.address + '"})'])
    }
    function closeCurrent() {
        const now = currentItem()
        if (blank && gapAt) return removeGap(gapAt)
        if (now && now.locked) return leave()
        if (activeTab && online) send("close_tab", {id: activeTab.id})
        // Without news from Chrome its window may hold many pages: they are not closed all at once.
        else if (focused && !Logic.isChrome(focused)) dispatch(['hl.dsp.window.close({window="address:' + focused.address + '"})'])
    }
    // Give a page its own native window (no reload), then continue with its address.
    // small: one without tabs, which may be narrow (an extension older than 3.6 does not know them).
    function ownWindow(item, done, small) {
        if (item.kind !== "tab") return done(item.address)
        const tab = tabs.find(t => t.id === item.id)
        if (!tab) return
        const change = !!small && tab.popup === false
        if (!change && tabs.filter(t => t.windowId === tab.windowId).length === 1) { if (valid(chromeMap[tab.windowId])) done(chromeMap[tab.windowId]); return }
        awaitWindow(tab.id, tab.windowId, done)
        send("split_tab", {id: tab.id, small: change})
    }
    function awaitWindow(tabId, windowId, done) {
        detaching = {known: windows.map(Logic.identity), tabId: tabId, windowId: windowId, done: done}
        detachTimeout.restart()
    }
    function settleDetach() {
        const d = detaching
        if (!d) return
        const tab = tabs.find(t => t.id === d.tabId)
        if (d.tabId !== null && (!tab || tab.windowId === d.windowId)) return
        const created = windows.find(w => Logic.isChrome(w) && !d.known.includes(Logic.identity(w)))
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
            // The last of its group: nothing that is already on the screen changes its place in the list.
            const group = all.filter(i => target.view !== null && i.view === target.view).map(i => i.key), last = Math.max.apply(null, [target.key].concat(group).map(k => order.indexOf(k)))
            order = Logic.moved(order, item.key, last + 1)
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
    function currentItem() { return items.find(i => i.active) || (lowItem && lowItem.active ? lowItem : undefined) }
    // The last page seen on the main part of the screen, other than this one.
    function lastItem(except) { const k = recent.find(k => k !== except && pages.some(i => i.key === k)); return pages.find(i => i.key === k) }
    // The page on screen, or the one behind a floating page.
    function backItem() { const now = currentItem(); return now && !now.hover && !now.low ? now : items.find(i => i.shown && !i.low && !i.hover) || lastItem() }
    function beside(item) {
        if (item.view !== null) separate(item)
        else join(backItem(), item)
    }
    function splitToggle() {
        const now = currentItem()
        if (!now) return
        if (now.low) return
        // A floating page settles beside the page behind it.
        if (now.hover) return floatBack(now, true)
        if (now.view !== null) return items.filter(i => i.view === now.view && i.key !== now.key).forEach(separate)
        const last = windows.filter(w => w.address !== now.address && !w.floating).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0]
        // With everything in one Chrome window, take the next page of the list.
        join(now, last && items.find(i => i.address === last.address && (i.kind === "window" || i.paneActive)) || Logic.neighbour(pages, now.key, 1))
    }
    function newPane() {
        const now = backItem()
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

    // The compositor puts one page on the left and piles up the others: from four on, half of them go to the left.
    property string gridTried: ""
    function gridFit() {
        const c = Logic.columns(windows), text = [c.view, c.left.length, c.right.length].join()
        if (!c.change || detaching || text === gridTried) return
        gridTried = text; gridAgain.restart()
        dispatch(Array(Math.abs(c.change)).fill('hl.dsp.layout("' + (c.change > 0 ? "addmaster" : "removemaster") + '")'))
        wmDebounce.restart()
    }
    Timer { id: gridAgain; interval: 1500; onTriggered: root.gridTried = "" }
    // The screen follows the list: its pages from left to right, then from top to bottom.
    function arrange() {
        const c = Logic.columns(windows)
        if (c.change || detaching || starting || held) return
        const swaps = Logic.exchanges(windows, all.filter(i => i.view === c.view && i.address).map(i => i.address)), text = c.view + JSON.stringify(swaps)
        if (!swaps.length || text === gridTried) return
        gridTried = text; gridAgain.restart()
        dispatch(swaps.map(s => 'hl.dsp.window.swap({window="address:' + s[0] + '",target="address:' + s[1] + '"})'))
        wmDebounce.restart()
    }
    // A group is drawn as it is on the screen when the bar is wide enough for two names side by side.
    readonly property var cells: expanded && panel.width >= 320 ? Logic.cells(listed, windows, panel.width - Px.gap, Px.gap, i => rowHeight + deckTall(i), Px.at) : ({})
    function rowAt(x, y) {
        for (let i = 0; i < listed.length; i++) {
            const it = list.itemAtIndex(i), f = it && it.face
            if (f && x >= f.x && x < f.x + f.width && y >= it.y + f.y && y < it.y + f.y + f.height) return {index: i, part: (y - it.y - f.y) / f.height, cell: it.cell}
        }
        return null
    }

    // ---- Floating pages ------------------------------------------------------------------
    // One comes in front, and leaves (without closing) as soon as something behind it is chosen.
    // Kept in front, it stays over every page. Put away, it waits in a hidden view.
    property string lastFloat: ""
    readonly property var room: { const s = screenOf; return {x: s.x + panel.width, y: s.y, w: s.width - panel.width, h: s.height} }
    function win(address) { return 'window="address:' + address + '"' }
    Timer { id: floatHold; interval: 600; onTriggered: root.settleFloats() }
    function change(address, values) { windowsText = ""; windows = windows.map(w => w.address === address ? Object.assign({}, w, values) : w) }
    // box and kept: as remembered from the last session, then it starts put away.
    function floatOut(item, at, box, kept) {
        if (item && item.low) return lowEnd(at ? () => floatOut(all.find(i => i.key === item.key), at) : null)
        if (!item || item.hover || detaching) return
        // What will be behind: the page on screen, or the previous one when that page itself comes out.
        const now = backItem(), rest = item.view !== null ? items.find(i => i.view === item.view && i.key !== item.key) : null
        const behind = now && now.key !== item.key ? now : rest || lastItem(item.key) || pages.find(i => i.key !== item.key)
        ownWindow(item, a => {
            const b = Logic.floatBox(room, at, box), back = behind && all.find(i => i.key === behind.key), w = back && windows.find(c => c.address === back.address)
            floatHold.restart(); lastFloat = item.key
            const calls = ['hl.dsp.window.tag({tag="+hover",' + win(a) + '})', 'hl.dsp.window.float({action="enable",' + win(a) + '})', 'hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(a) + '})', 'hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(a) + '})']
            if (box && !kept) calls.push(moveCall(a, '"special:hover"', false))
            else if (w) { calls.push(moveCall(a, w.workspace.id, true), focusCall(a)); if (back.kind === "tab" && !back.paneActive) send("activate_tab", {id: back.id, quick: true}) }
            if (kept) calls.push('hl.dsp.window.pin({action="enable",' + win(a) + '})')
            dispatch(calls)
            change(a, {tags: ["hover"], floating: true, pinned: !!kept, at: [b.x, b.y], size: [b.w, b.h], workspace: box && !kept ? {id: -98, name: "special:hover"} : w ? w.workspace : (windows.find(c => c.address === a) || {}).workspace})
            refresh()
        })
    }
    // Passwords, file choices, sign-in pages and video float by themselves: they join the others, at their own size.
    // Each one once: the next reading of the windows may still be the one from before.
    property var welcomed: ({})
    function welcome() {
        const calls = []
        for (const w of Logic.arrivals(windows)) {
            if (welcomed[w.address]) continue
            welcomed[w.address] = true
            const b = Logic.keepInside(room, w.at[0], w.at[1], Math.min(w.size[0], room.w - 24), Math.min(w.size[1], room.h - 24)), x = Math.max(room.x + 12, b.x), y = Math.max(room.y + 12, b.y)
            calls.push('hl.dsp.window.tag({tag="+hover",' + win(w.address) + '})', 'hl.dsp.window.tag({tag="+born",' + win(w.address) + '})')
            if (b.w !== w.size[0] || b.h !== w.size[1]) calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(w.address) + '})')
            if (x !== w.at[0] || y !== w.at[1]) calls.push('hl.dsp.window.move({x=' + x + ',y=' + y + ',' + win(w.address) + '})')
            lastFloat = "w" + w.address
            w.tags = (w.tags || []).concat(["hover", "born"])
        }
        if (calls.length) { floatHold.restart(); dispatch(calls); refresh() }
        if (!strays.running && Logic.popups(popups, windows, chromeMap).length) strays.restart()
    }
    // Never under the bar: some programs (Windows ones above all) place themselves again after they have opened, and
    // the bar may get wider. A program that insists is left alone after a few times.
    property var pushed: ({})
    function pushOut() {
        if (grab || sizing) return
        const mid = screenOf.x + screenOf.width / 2, calls = [], now = Date.now()
        for (const w of windows) {
            const b = Logic.hovering(w) && w.mapped !== false && !w.fullscreen ? Logic.aside(room, mid, w.at, w.size) : null
            if (!b) continue
            const p = pushed[w.address] && now - pushed[w.address].since < 4000 ? pushed[w.address] : pushed[w.address] = {since: now, count: 0}
            if (++p.count > 8) continue
            if (b.w !== w.size[0]) calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(w.address) + '})')
            calls.push('hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(w.address) + '})')
        }
        if (calls.length) { dispatch(calls); pushAgain.restart() }
    }
    // The compositor does not tell when a window moves or changes its size by itself: looked at again after a click, and
    // slowly while an old kind of window, the only ones that do it, floats on the screen.
    Timer { id: pushAgain; interval: 250; onTriggered: root.readWindows() }
    Timer { interval: 1500; repeat: true; running: root.windows.some(w => w.xwayland && Logic.hovering(w) && !/^special/.test(w.workspace.name)); onTriggered: root.readWindows() }
    onRoomChanged: pushSoon.restart()
    Timer { id: pushSoon; interval: 60; onTriggered: root.pushOut() }
    // The page may still change the name of its window: once it is quiet.
    Timer {
        id: strays; interval: 80
        onTriggered: { for (const w of root.online ? Logic.popups(root.popups, root.windows, root.chromeMap) : []) {
            const b = Logic.floatBox(root.room, null, [root.room.x + (root.room.w - 540) / 2, root.room.y + (root.room.h - 680) / 2, 540, 680])
            const under = root.windows.filter(c => !c.floating && !/^special/.test(c.workspace.name) && c.address !== w.address && c.focusHistoryID >= 0).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0], a = w.address
            root.welcomed[a] = true; floatHold.restart(); root.lastFloat = "w" + a
            root.dispatch(['hl.dsp.window.tag({tag="+hover",' + root.win(a) + '})', 'hl.dsp.window.tag({tag="+born",' + root.win(a) + '})', 'hl.dsp.window.fullscreen_state({internal=0,client=0,action="set",' + root.win(a) + '})', 'hl.dsp.window.float({action="enable",' + root.win(a) + '})',
                'hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + root.win(a) + '})', 'hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + root.win(a) + '})'].concat(under ? [root.moveCall(a, under.workspace.id, true)] : [], [root.focusCall(a)]))
            root.change(a, {tags: ["hover", "born"], floating: true, at: [b.x, b.y], size: [b.w, b.h], workspace: under ? under.workspace : w.workspace}); root.refresh()
        } }
    }
    // Back in the list as a page of its own, or beside the page behind it.
    function floatBack(item, beside) {
        if (!valid(item.address)) return
        const back = beside ? backItem() : null, w = back && windows.find(c => c.address === back.address)
        floatHold.restart()
        dispatch(['hl.dsp.window.pin({action="disable",' + win(item.address) + '})', moveCall(item.address, w ? w.workspace.id : '"emptynm"', true), 'hl.dsp.window.float({action="disable",' + win(item.address) + '})', 'hl.dsp.window.tag({tag="-hover",' + win(item.address) + '})', focusCall(item.address)])
        change(item.address, {tags: [], floating: false, pinned: false})
    }
    function showFloat(item) {
        if (!valid(item.address)) return
        page = ""; endEdit()
        const back = blank ? null : backItem()
        // Without a known row, over whatever was last on screen.
        const w = back && windows.find(c => c.address === back.address) || (blank ? null : windows.filter(c => !c.floating && c.focusHistoryID >= 0).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0])
        floatHold.restart(); lastFloat = item.key
        dispatch((item.kept ? [] : [moveCall(item.address, w ? w.workspace.id : '"emptynm"', true)]).concat([focusCall(item.address), 'hl.dsp.window.bring_to_top()']))
        if (item.kind === "tab" && !item.paneActive) send("activate_tab", {id: item.id, quick: true})
        // The one that was in front makes room.
        for (const f of floats) if (f.shown && !f.kept && f.address !== item.address) hideFloat(f)
    }
    function hideFloat(item) {
        if (!valid(item.address)) return
        dispatch((item.kept ? ['hl.dsp.window.pin({action="disable",' + win(item.address) + '})'] : []).concat([moveCall(item.address, '"special:hover"', false)]))
    }
    function toggleFloat() {
        const front = floats.find(i => i.active) || floats.find(i => i.shown && !i.kept)
        if (front) return hideFloat(front)
        const last = floats.find(i => i.key === lastFloat) || floats[0]
        last ? showFloat(last) : floatOut(currentItem())
    }
    // Left in front unless something behind is really clicked, or another page is chosen in the bar:
    // the focus alone may move with the pointer.
    function settleFloats() {
        const w = focused
        if (!w || floatHold.running || grab || w.floating) return
        for (const c of windows) if (Logic.hovering(c) && !c.pinned && c.workspace.id !== w.workspace.id && !/^special/.test(c.workspace.name)) putAway(c.address)
    }
    function putAway(address) { dispatch([moveCall(address, '"special:hover"', false)]) }
    function clicked() {
        if (menu.visible && !menuOver.hovered) menu.visible = false
        if (windows.some(c => Logic.hovering(c) && !/^special/.test(c.workspace.name))) pushAgain.restart()
        const front = windows.filter(c => Logic.hovering(c) && !c.pinned && !/^special/.test(c.workspace.name))
        if (front.length && !grab) pointer((x, y) => {
            if (x < room.x || windows.some(c => c.floating && !/^special/.test(c.workspace.name) && Logic.within(c, x, y, 10))) return
            front.forEach(c => putAway(c.address))
        })
    }
    // Moving and resizing: the pointer is read from the compositor, so that the page follows it exactly.
    property var grab: null
    property bool grabAsked: false
    function pointer(done) { hypr.ask("cursorpos", text => { const p = text.split(",").map(Number); if (p.length === 2 && !isNaN(p[0] + p[1])) done(p[0], p[1]) }) }
    function grabStart(address, mode) {
        pointer((x, y) => {
            const under = windows.filter(c => Logic.hovering(c) && !/^special/.test(c.workspace.name) && x >= c.at[0] && y >= c.at[1] && x < c.at[0] + c.size[0] && y < c.at[1] + c.size[1]).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0]
            const w = address ? windows.find(c => c.address === address) : under
            if (w) { grab = {address: w.address, mode: mode, px: x, py: y, x: w.at[0], y: w.at[1], w: w.size[0], h: w.size[1], now: {x: w.at[0], y: w.at[1], w: w.size[0], h: w.size[1]}}; if (!w.focusHistoryID !== true) dispatch([focusCall(w.address)]) }
        })
    }
    function grabStep(x, y) {
        const g = grab, dx = x - g.px, dy = y - g.py
        const b = g.mode === "move" ? Logic.keepInside(room, g.x + dx, g.y + dy, g.w, g.h) : Logic.stretched(room, g, g.mode, dx, dy)
        if (b.x === g.now.x && b.y === g.now.y && b.w === g.now.w && b.h === g.now.h) return
        dispatch((b.w !== g.now.w || b.h !== g.now.h ? ['hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(g.address) + '})'] : []).concat(['hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(g.address) + '})']))
        grab = Object.assign({}, g, {now: b})
    }
    function grabEnd() { const g = grab; grab = null; if (g) { change(g.address, {at: [g.now.x, g.now.y], size: [g.now.w, g.now.h]}); refresh(); settled.restart() } }
    Timer { interval: 8; repeat: true; running: !!root.grab; onTriggered: if (!root.grabAsked) { root.grabAsked = true; root.pointer((x, y) => { root.grabAsked = false; if (root.grab) root.grabStep(x, y) }) } }

    // ---- The page at the bottom of the bar -------------------------------------------------
    // Any page or window, and the real one: it is laid under a hole of the bar and stays on the screen whatever is
    // open beside it. The bar only decides where the hole is; everything inside belongs to the window.
    property var low: null
    property real lowHeight: 0
    // Height of what keeps its own shape (a game, a player), for a width of 1.
    property real lowShape: .75
    readonly property var lowItem: low ? all.find(i => i.key === low.key) || null : null
    readonly property var lowWin: lowItem ? windows.find(w => w.address === lowItem.address) || null : null
    readonly property bool lowDocked: !!lowWin && Logic.docked(lowWin)
    readonly property real lowWide: panel.width - Px.gap
    // All the room there is.
    readonly property real lowMost: Math.max(60, body.height - sheet.others)
    readonly property real lowTall: Px.at(lowHeight > 1 ? Math.min(lowMost, lowHeight) : Math.min(body.height * .6, lowWide * lowShape))
    readonly property real lowTop: body.y + bottom.y + lowView.y
    readonly property bool lowOpen: lowDocked && lowView.visible
    // Where the window goes: a little larger than the hole when the zoom gives fractions, never smaller.
    readonly property var lowBox: ({x: screenOf.x, y: screenOf.y + Math.floor(lowTop), w: Math.ceil(lowWide), h: Math.ceil(lowTop + lowTall) - Math.floor(lowTop)})
    property string lowPlaced: ""
    // Chrome refuses to be narrower than 500, except for its small windows without tabs: the page moves into one, as
    // it is, and back into an ordinary window when it returns to the list. These are the ones we made.
    property var lowTabs: ({})
    function lowMine(t) {
        if (!lowTabs[t.id] && (windows.some(w => Logic.small(w) && w.title === t.title) || waiting.some(r => r.low && r.kind === "tab" && r.url === t.url))) lowTabs[t.id] = true
        return !!lowTabs[t.id]
    }
    function dock(address) {
        const a = win(address), w = windows.find(c => c.address === address)
        lowPlaced = ""
        dispatch(['hl.dsp.window.tag({tag="+low",' + a + '})', 'hl.dsp.window.float({action="enable",' + a + '})'].concat(w && Logic.isChrome(w) ? ['hl.dsp.window.fullscreen_state({internal=0,client=2,action="set",' + a + '})'] : []))
        change(address, {tags: ["low"], floating: true, pinned: false})
    }
    Timer { id: lowSoon; interval: 16; onTriggered: root.lowPlace() }
    onLowBoxChanged: lowSoon.start()
    onExpandedChanged: lowSoon.start()
    function lowPlace() {
        const w = lowWin, b = lowBox
        if (!w || !lowDocked) return
        const a = win(w.address), away = /^special/.test(w.workspace.name)
        // A folded bar has no room for it, a full screen page no place: it waits out of sight, and goes on playing.
        if (!expanded || windows.some(c => c.fullscreen > 1 && c.address !== w.address && focused && c.workspace.id === focused.workspace.id)) {
            if (!away) { dispatch(['hl.dsp.window.pin({action="disable",' + a + '})', moveCall(w.address, '"special:low"', false)]); change(w.address, {pinned: false, workspace: {id: -97, name: "special:low"}}) }
            return
        }
        const text = [w.address, b.x, b.y, b.w, b.h].join(), calls = []
        if (text !== lowPlaced) calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + a + '})', 'hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + a + '})')
        if (away || !w.pinned) calls.push(moveCall(w.address, '"+0"', false), 'hl.dsp.window.pin({action="enable",' + a + '})')
        if (!calls.length) return
        lowPlaced = text; lowFit.restart()
        dispatch(calls)
        change(w.address, {pinned: true, workspace: away && focused ? focused.workspace : w.workspace})
    }
    // One that refuses to be so narrow: the bar makes room for it.
    Timer {
        id: lowFit; interval: 700
        onTriggered: {
            const w = root.lowWin
            if (!w || !root.lowDocked || !root.expanded || root.sizing || w.size[0] <= root.lowBox.w + 1 || root.barWidth >= root.barMost) return
            root.barWidth = Math.min(root.barMost, w.size[0] + Math.ceil(Px.gap)); root.setting("set_bar", {width: root.barWidth})
        }
    }
    function lowPut(item, height) {
        if (!item || item.kind === "gap" || item.born || item.low || detaching) return
        page = ""; endEdit()
        if (low) return lowEnd(() => lowPut(all.find(i => i.key === item.key), height))
        const now = backItem()
        const behind = now && now.key !== item.key ? now : lastItem(item.key) || pages.find(i => i.key !== item.key)
        const seen = item.shown, was = windows.find(w => w.address === item.address)
        lowShape = was && !Logic.bends(was) ? Math.max(.2, Math.min(2, was.size[1] / Math.max(1, was.size[0]))) : .75
        if (item.kind === "tab") lowTabs[item.id] = true
        ownWindow(item, a => {
            const fresh = a !== item.address
            lowHeight = height > 1 ? height : 0; low = {key: item.key}
            lowHold.restart()
            if (item.hover) dispatch(['hl.dsp.window.pin({action="disable",' + win(a) + '})', 'hl.dsp.window.tag({tag="-hover",' + win(a) + '})'])
            if (!Logic.docked(windows.find(w => w.address === a))) dock(a)
            refresh(); lowPlace()
            const back = behind && all.find(i => i.key === behind.key)
            if (back && (seen || fresh)) open(back)
            else if (seen || fresh) { blank = true; dispatch(['hl.dsp.focus({workspace="emptynm"})']); refresh() }
        }, true)
    }
    // Back on the main part of the screen. Its row never left the list.
    function lowEnd(then) {
        const w = lowWin, i = lowItem, tab = i && i.kind === "tab" ? tabs.find(t => t.id === i.id) : null
        low = null; lowHold.restart()
        const done = () => { refresh(); if (then) then(); else if (i) { const row = all.find(o => o.key === i.key); if (row) open(row) } }
        if (!w || !Logic.docked(w)) return done()
        if (tab && tab.popup && online) {
            awaitWindow(tab.id, tab.windowId, done)
            return send("split_tab", {id: tab.id})
        }
        const a = win(w.address)
        dispatch(['hl.dsp.window.pin({action="disable",' + a + '})', moveCall(w.address, '"emptynm"', true), 'hl.dsp.window.float({action="disable",' + a + '})', 'hl.dsp.window.tag({tag="-low",' + a + '})'])
        change(w.address, {tags: [], floating: false, pinned: false, workspace: {id: -1000 - parseInt(w.address.slice(-6), 16), name: ""}})
        done()
    }
    function lowToggle() { const now = all.find(i => i.active); now && now.low ? lowEnd() : now ? lowPut(now) : lowItem && open(lowItem) }
    // While it is being put down, the windows are still those from before.
    Timer { id: lowHold; interval: 600; onTriggered: root.refresh() }
    function lowFollow() {
        if (!low || starting || detaching || lowHold.running) return
        const i = lowItem
        if (!i) { if (online || low.key[0] === "w") { low = null; lowPlaced = "" } return }
        if (!valid(i.address)) return
        // Another page was opened in its window.
        if (i.kind === "tab" && !i.paneActive) return lowEnd()
        if (!lowDocked) dock(i.address)
        lowPlace()
    }
    property var relow: null

    // ---- Dragging rows -----------------------------------------------------------------
    function orderAt(index) { const at = listed[index], end = listed[listed.length - 1]; return at ? order.indexOf(at.key) : end ? order.indexOf(end.key) + 1 : order.length }
    property real dragX: 0
    // Dropped here, it leaves its group: the pointer is on none of the pages of the group.
    property bool dropOut: false
    function dragMove(y, over_, x) {
        if (x !== undefined) dragX = x
        dragY = y; overSpace = over_ || ""
        overLow = !dragOut && !overSpace && !drag.low && y > list.height
        if (dragOut || overLow) { hold.stop(); overKey = ""; mergeKey = ""; edgeScroll.stop(); return }
        const at = rowAt(Math.max(1, Math.min(list.width - 2, dragX)), y + list.contentY), over = at && listed[at.index], part = at ? at.part : 0, cell = at ? at.cell : null
        // The edges of a row are the places before and after it. In a group drawn as the screen, only its own edges.
        const before = part < .2 && (!cell || cell.top), after = part > .8 && (!cell || cell.bottom), mates = !!over && over.view !== null && over.view === drag.view
        dropOut = !mates
        const inside = over && over.key !== drag.key && !over.low && !drag.low && !over.hover && !drag.hover && (cell && mates || !before && !after) ? over.key : ""
        if (inside && (over.kind === "gap" || cell && mates)) { hold.stop(); overKey = ""; mergeKey = inside }
        else if (inside !== overKey || mergeKey !== inside && !hold.running) { overKey = inside; mergeKey = ""; inside ? hold.restart() : hold.stop() }
        const first = cell ? listed.findIndex(i => i.view === over.view) : 0
        dropIndex = !at ? (y < 0 ? 0 : listed.length) : cell ? first + (part < .5 ? 0 : listed.filter(i => i.view === over.view).length) : at.index + Math.round(part)
        edgeScroll.running = (y < 20 && list.contentY > 0) || (y > list.height - 20 && list.contentY < list.contentHeight - list.height)
    }
    function dragEnd() {
        const item = drag, target = items.find(i => i.key === mergeKey), index = dropIndex, rows = listed, to = overSpace, out = dragOut, down = overLow, leave = dropOut
        cancelDrag()
        if (down) { refresh(); return lowPut(items.find(i => i.key === item.key)) }
        if (out) { refresh(); return floatOut(items.find(i => i.key === item.key), out) }
        if (to) return to === space ? refresh() : moveToSpace(item, to)
        if (target && target.kind === "gap") { refresh(); return placeAt(target.place, item) }
        if (target) {
            // Already together: they exchange their places.
            if (item.view === null || item.view !== target.view) join(target, item)
            else order = order.map(k => k === item.key ? target.key : k === target.key ? item.key : k)
            refresh(); return arrange()
        }
        order = Logic.moved(order, item.key, orderAt(index))
        // Leaving a side-by-side block by dropping outside of it.
        if (item.view !== null) {
            const block = rows.map((r, i) => r.view === item.view ? i : -1).filter(i => i >= 0)
            if (leave || index < block[0] || index > block[block.length - 1] + 1) separate(item)
        }
        if (item.kind === "tab") setting("move_tab", {id: item.id, index: Logic.tabIndex(all, order, item)})
        refresh(); arrange()
    }
    function cancelDrag() { drag = null; dragOut = null; overLow = false; overSpace = ""; overKey = ""; mergeKey = ""; dropIndex = -1; hold.stop(); edgeScroll.stop() }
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
                    oldPins = s.settings.pins || []
                    if (JSON.stringify(workspaces) !== JSON.stringify(s.settings.workspaces || [])) workspaces = s.settings.workspaces || []
                    if (!sizing) barWidth = s.settings.width || 240
                    used = s.settings.used || {}
                    if (JSON.stringify(spaces) !== JSON.stringify(s.settings.spaces || [])) spaces = s.settings.spaces || []
                    if (s.settings.clock) clockFormat = s.settings.clock.format
                    if (!settingsLoaded) { expanded = !s.settings.compact; settingsLoaded = true }
                }
                if (s.extension) Logic.setOwn(s.extension)
                const small = online && s.popups || []
                tabs = online ? s.tabs.concat(small.filter(lowMine)) : []; popups = small.filter(t => !lowMine(t))
                refresh(); askSounds(); if (popups.length) welcome()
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
    property var opening: null
    Timer { id: openingEnd; interval: 5000; onTriggered: root.opening = null }
    // New pages go to a full view, never into a page that is shown side by side.
    // A page alone in its view: new pages open in its window, so that nothing shown together is disturbed.
    function homeTab() { return tabs.find(t => t.paneActive && all.some(i => i.id === t.id && i.view === null && !i.hover && !i.low)) }
    function createTab(url) {
        const alone = homeTab()
        if (online && tabs.length && !alone) send("new_pane", url ? {url: url} : {})
        else send("create_tab", Object.assign(alone ? {windowId: activeTab && all.some(i => i.id === activeTab.id && i.view === null && !i.hover && !i.low) ? activeTab.windowId : alone.windowId} : {}, url ? {url: url} : {}))
    }
    function favicon(u) {
        // Only accept embedded raster icons; no external image requests by the shell.
        return /^data:image\/(png|jpeg|webp|gif|x-icon|vnd.microsoft.icon);base64,/i.test(u || "") ? u : ""
    }
    // ---- Address field -----------------------------------------------------------------
    // Opening from the folded bar unfolds it only for the time of the choice.
    property bool foldBack: false
    function edit(fresh) {
        if (!expanded) { expanded = true; foldBack = true }
        page = ""; naming = null; newTab = fresh || !activeTab; listing = true; query = ""; asked = null
        address.text = newTab ? "" : activeTab.url
        editing = true
        address.forceActiveFocus(); address.select(address.length, 0)
    }
    property bool clickedAway: false
    function endEdit() {
        const typing = editing || paged
        editing = false; listing = false; query = ""; naming = null; talkShown = false
        // A panel stays open, and keeps the keyboard.
        if (page !== "") return keepFocus.forceActiveFocus()
        paged = false
        if (foldBack) { foldBack = false; expanded = false }
        // Otherwise the field would start editing again when the bar next gets the keyboard.
        keepFocus.forceActiveFocus()
        // Give the keyboard back to the window that had it, unless another one just took it.
        if (typing && !clickedAway && focused) dispatch([focusCall(focused.address)])
    }
    // ---- Claude: a question typed in the field, answered under it -------------------------
    // The last conversation stays at hand in the list until the next one.
    property var talk: null
    property bool talkShown: false
    readonly property string asker: Quickshell.shellDir + "/ask.sh"
    function askClaude(question) {
        const goOn = talkShown && talk && talk.id && !talk.failed
        if (!question || asking.running) return
        talk = {id: goOn ? talk.id : "", busy: true, failed: false, doing: "…", turns: (goOn ? talk.turns : []).concat([{question: question, answer: ""}])}
        talkShown = true; query = ""; address.text = ""; listing = true
        asking.question = question; asking.command = [asker, "ask"].concat(goOn ? [talk.id] : []); asking.stdinEnabled = true; asking.running = true
    }
    Process {
        id: asking
        property string question
        onStarted: { write(question + "\n"); stdinEnabled = false }
        stdout: SplitParser { onRead: line => { if (root.talk) root.talk = Logic.heard(root.talk, line) } }
        onExited: code => { if (root.talk && root.talk.busy) root.talk = Logic.heard(root.talk, JSON.stringify({type: "result", is_error: true, result: root.talk.turns[root.talk.turns.length - 1].answer || "Claude did not answer. Check the connection, or open a terminal and type: claude"})) }
    }
    function talkOn() { const id = talk.id; endEdit(); terminal(["bash", "-c", 'cd "$("$1" where)" && exec claude --resume "$2"', "claude", asker, id]) }

    // ---- Panels: one at a time, rising from the bottom of the bar -------------------------
    // Left by their cross, Escape, their icon again, or a click anywhere else.
    property bool paged: false
    property string cameFrom: ""
    function show(name) {
        if (page === name) return leavePage()
        const fold = !expanded || foldBack
        cameFrom = page === "settings" ? page : ""
        expanded = true; page = name; endEdit(); foldBack = fold
    }
    function leavePage() { page = ""; endEdit() }
    // Something else was chosen: the keyboard already is where it belongs.
    function dropPage() { clickedAway = true; leavePage(); clickedAway = false }
    function typing(on) { if (on) editing = true; else if (editing) page === "" ? endEdit() : (editing = false, keepFocus.forceActiveFocus()) }
    readonly property string focusedAt: focused ? focused.address : ""
    onFocusedAtChanged: if (page !== "") dropPage()
    onPageChanged: {
        pendingPower = ""
        if (page !== "") paged = true
        if (page === "settings") { zoomList.running = true; if (personal) ask("status") }
        if (page === "keys") hypr.ask("j/binds", text => { try { shortcuts = Logic.shortcuts(JSON.parse(text)) } catch(e) {} })
    }
    // Reload turns into a cross while the page loads, as in Chrome. It does so at once, before Chrome says so.
    readonly property bool loading: !!activeTab && (activeTab.loading === true || reloading.running)
    Timer { id: reloading; interval: 400 }
    function reload() { reloading.restart(); send("reload", here) }
    // The page these buttons speak about, also when it is the one at the bottom.
    readonly property var here: activeTab ? {id: activeTab.id} : ({})
    // Escape is Chrome's own key for this: the extension needs no right over the pages.
    function stopLoading() {
        reloading.stop()
        const w = windows.find(c => c.address === (all.find(i => i.active) || {}).address)
        if (w && Logic.isChrome(w)) dispatch([focusCall(w.address), 'hl.dsp.send_shortcut({mods="",key="Escape",' + win(w.address) + '})'])
    }
    // The tab asked for by "+": an address typed faster than Chrome answers waits for it.
    property var asked: null
    Timer { id: askedEnd; interval: 4000; onTriggered: { const a = root.asked; root.asked = null; if (a && a.url) root.createTab(a.url) } }
    function fillAsked() {
        const t = asked && asked.url && tabs.find(t => !asked.known.includes(t.id))
        if (!t) return
        const url = asked.url
        asked = null; askedEnd.stop()
        send("activate_tab", {id: t.id}); send("navigate_active", {url: url})
    }
    // The bar hides the menu of Chrome: its own pages are commands here.
    function chromePage(path) { if (online) { opening = tabs.map(t => t.id); openingEnd.restart() } createTab("chrome://" + path) }
    function openPage(url) {
        if (!/^https?:\/\//i.test(url)) return false
        const there = all.find(i => i.kind === "tab" && Logic.samePage(i.url, url))
        if (there) { open(there); return true }
        page = ""; endEdit()
        if (online) { opening = tabs.map(t => t.id); openingEnd.restart() }
        createTab(url)
        return true
    }
    function goTo(url) {
        if (/^chrome:\/\/restart\/?$/i.test(url)) return restartChrome()
        const fresh = newTab
        clickedAway = true; endEdit(); clickedAway = false
        if (fresh && asked) { asked = {known: asked.known, url: url}; askedEnd.restart(); return fillAsked() }
        // An empty new tab is used rather than opening a second one.
        if (fresh && !(activeTab && /^chrome:\/\/new/i.test(activeTab.url))) { if (online) { opening = tabs.map(t => t.id); openingEnd.restart() } createTab(url) } else send("navigate_active", {url: url})
    }
    function choose(row) {
        if (row.kind === "app") launch(row.app.entry)
        else if (row.kind === "ask") askClaude(row.question)
        else if (row.kind === "talk") talkShown = true
        else if (row.kind === "open") {
            const empty = newTab && activeTab && activeTab.id !== row.item.id && /^chrome:\/\/new/i.test(activeTab.url) ? activeTab.id : 0
            open(row.item)
            if (empty) send("close_tab", {id: empty})
        }
        else if (row.kind === "web") goTo(row.url)
        // Turning off asks once more and stays in the list meanwhile.
        else if (row.kind === "action") { if (!row.action.power) { endEdit(); act(row.action) } else if (pendingPower !== row.action.id) pendingPower = row.action.id; else { endEdit(); turnOff(row.action.id) } }
        else if (row.kind === "file") { endEdit(); run([finder, "open", row.file.path, row.file.project ? "project" : "file"]) }
        else if (row.kind === "sum") { endEdit(); run(["wl-copy", "--", row.value]) }
        else newPage()
    }
    function submit() { talking ? askClaude(address.text.trim()) : choosing && choices[choice] ? choose(choices[choice]) : goTo(Logic.toUrl(address.text)) }

    // Every command of the bar once: all are found by name in the field, the usual ones are tiles of the settings.
    readonly property var actions: [
        // French words are kept as search aliases.
        {id: "wifi", group: "link", tile: "Wi-Fi", text: "Wi-Fi", words: "network internet reseau connexion", glyph: "\uf1eb", on: !!status.network, run: () => show("wifi")},
        {id: "bluetooth", group: "link", tile: "Bluetooth", text: "Bluetooth", words: "headphones device casque", glyph: "\uf025", run: () => show("bluetooth")},
        {id: "tailscale", group: "link", tile: "Tailscale", text: "Tailscale", words: "vpn", glyph: "\uf6ff", on: !!status.ip, run: () => run(["tailscale", status.ip ? "down" : "up"])},
        {id: "phone", group: "link", tile: "Phone", text: "Phone", words: "kde connect telephone portable mobile android ring sonner envoyer", glyph: "\uf3cd", run: () => show("phone")},
        {id: "sound", text: "Sound", words: "volume mixer applications output microphone son melangeur casque micro", glyph: "\uf028", run: () => show("sound")},
        {id: "mute", text: sink && sink.audio && sink.audio.muted ? "Sound on" : "Mute", words: "silence volume couper son muet", glyph: "\uf6a9", run: () => { if (sink && sink.audio) sink.audio.muted = !sink.audio.muted }},
        {id: "drive", text: "Google Drive", words: "files cloud fichiers", glyph: "\uf0c2", on: !!status.drive, run: () => run(["systemctl", "--user", "restart", "rclone-drive.service"])},
        {id: "area", group: "take", tile: "Area", text: "Capture an area", words: "screenshot zone", glyph: "\uf125", run: () => run(["vanta-shot", "area"])},
        {id: "screen", group: "take", tile: "Screen", text: "Capture the screen", words: "screenshot ecran", glyph: "\uf030", run: () => run(["vanta-shot", "full"])},
        {id: "text", group: "take", tile: "Text", text: "Copy text from the screen", words: "ocr read image lire texte copier extraire", glyph: "\uf031", run: () => run(["vanta-shot", "text"])},
        {id: "video", group: "take", tile: recorder.running ? "Stop" : "Record", text: recorder.running ? "Stop recording" : "Record the screen", words: "video film", glyph: recorder.running ? "\uf04d" : "\uf03d", on: recorder.running, run: () => { recorder.running ? recorder.signal(2) : recorder.running = true }},
        {id: "lock", group: "power", tile: "Lock", text: "Lock the screen", words: "verrouiller session", glyph: "\uf023", run: () => run(["vanta-lock"])},
        {id: "keys", text: "Keyboard shortcuts", words: "help raccourcis touches", glyph: "\uf11c", on: page === "keys", run: () => show("keys")},
        {id: "clock", text: "Date and time", words: "clock seconds format heure horloge", glyph: "\uf017", run: () => show("clock")},
        {id: "low", text: lowItem && lowItem.active ? "Open this page large again" : "Put this page at the bottom", words: "picture in picture pip mini video player small keep in sight bas image incrustation", glyph: "\uf26c", run: () => lowToggle()},
        {id: "space", text: "New space", words: "group workspace espace groupe", glyph: "\uf5fd", run: () => newSpace(null)},
        {id: "restart-chrome", text: "Restart Chrome", words: "browser relaunch update redemarrer relancer navigateur chrome://restart", glyph: "\uf2f9", run: () => restartChrome()},
        {id: "chrome-settings", text: "Chrome settings", words: "options preferences reglages parametres navigateur browser", glyph: "\uf013", run: () => chromePage("settings")},
        {id: "chrome-sites", text: "Chrome site permissions", words: "options camera micro notifications pop-ups picture autorisations sites reglages", glyph: "\uf013", run: () => chromePage("settings/content")},
        {id: "chrome-extensions", text: "Chrome extensions", words: "options add-ons modules", glyph: "\uf12e", run: () => chromePage("extensions")},
        {id: "chrome-passwords", text: "Chrome passwords", words: "options mots de passe motdepasse", glyph: "\uf084", run: () => chromePage("password-manager/passwords")},
        {id: "chrome-downloads", text: "Chrome downloads", words: "telechargements fichiers", glyph: "\uf019", run: () => chromePage("downloads")},
        {id: "chrome-history", text: "Chrome history", words: "historique", glyph: "\uf1da", run: () => chromePage("history")},
        {id: "gather", text: "Gather all tabs", words: "chrome window regrouper", glyph: "\uf066", run: () => send("merge_panes")},
        {id: "suspend", group: "power", tile: "Sleep", text: "Sleep", words: "suspend veille", glyph: "\uf236", power: true},
        {id: "hibernate", text: "Hibernate", words: "hiberner", glyph: "\uf7a2", power: true},
        {id: "reboot", group: "power", tile: "Restart", text: "Restart the computer", words: "reboot redemarrer", glyph: "\uf2f9", power: true},
        {id: "poweroff", group: "power", tile: "Shut down", text: "Shut down the computer", words: "power off eteindre arreter", glyph: "\uf011", power: true},
        {id: "battery", text: "Battery", words: "power charge batterie", glyph: "\uf240", run: () => show("battery")},
        {id: "keylight", text: "Keyboard light", words: "keys backlight clavier touches eclairage retroeclairage", glyph: "\uf11c", run: () => { if (keyLight) setKeyLight((keyLight.value + 1) % (keyLight.max + 1)) }},
        {id: "clipboard", text: "Clipboard", words: "copy paste history presse papiers coller", glyph: "\uf0ea", run: () => show("clipboard")},
        {id: "reopen", text: "Reopen closed tab", words: "chrome undo rouvrir onglet annuler", glyph: "\uf2ea", run: () => undoClose()},
    ].concat(spaces.map(s => ({id: "space-" + s.id, text: s.name, words: "space espace", glyph: "\uf5fd", run: () => goSpace(s.id)}))).filter(a => personal || ["keys", "clock", "space", "gather", "reopen"].includes(a.id) || /^space-/.test(a.id))
    // The panel leaves the picture before it is taken.
    function act(a) { if (a.group === "take" || a.id === "lock") leavePage(); a.power ? power(a.id) : a.run() }

    // ---- Clipboard: Super+V lists what was copied; choosing pastes it ---------------------
    property var clips: []
    readonly property string clipTool: Quickshell.shellDir + "/clip.sh"
    function clipRead(line) {
        try { const c = JSON.parse(line); clips = (c.forget ? [] : [c]).concat(clips.filter(o => o.id !== (c.forget || c.id))) } catch(e) {}
    }
    function clipPaste(c) {
        const w = focused; leavePage()
        run([clipTool, "paste", c.id, w && /^(foot|kitty|footclient|alacritty)/i.test(w.class) ? "CTRL SHIFT" : "CTRL", w ? w.address : ""])
    }
    function clipForget(c) { clips = clips.filter(o => o.id !== c.id); run([clipTool, "forget", c.id]) }
    Process { running: root.personal; command: ["bash", "-c", '"$0" list; exec "$0" watch', root.clipTool]; stdout: SplitParser { onRead: line => root.clipRead(line) } }

    // ---- Date and time: one Qt format, written by hand or by a preset ---------------------
    property string clockFormat: "HH:mm  ddd d MMM"
    function clockWrite(format) { return clock.date.toLocaleString(Qt.locale("en_US"), format) }
    readonly property string clockText: clockWrite(clockFormat)
    function setClock(format) { clockFormat = format; setting("set_clock", {format: format, names: []}) }

    // ---- Notifications: shown in the bar for a moment, then kept behind the bell ----------
    property var fresh: []
    property var came: ({})
    function age(n) { const at = came[n.id]; return at ? Logic.ago(clock.date.getTime() - at) : "" }
    property bool quiet: false
    readonly property var notes: server.item ? server.item.trackedNotifications.values : []
    readonly property var freshNotes: notes.filter(n => fresh.includes(n.id)).reverse()
    function openNote(n) {
        const main = n.actions.find(a => a.identifier === "default"), name = (n.desktopEntry || n.appName).toLowerCase()
        const w = windows.find(w => (w.class || "").toLowerCase() === name)
        if (page === "notes") leavePage()
        if (w && !main) dispatch([focusCall(w.address)])
        if (main) main.invoke(); else n.dismiss()
    }
    // ---- What plays, row by row: its controls unfold right under it ------------------------
    readonly property var streams: Pipewire.nodes.values.filter(n => n.isStream && n.isSink && n.audio)
    PwObjectTracker { objects: root.streams }
    readonly property var heard: Logic.playing(all, Mpris.players.values, streams, windows)
    property var decks: ({})
    // Which of its two lines it has, and their height.
    function deckParts(i) {
        if (!i.deck || !personal || !expanded) return null
        const h = heard.rows[i.key], s = i.sound, own = h && h.player && i.kind !== "tab" && h.player.volumeSupported && h.player.canControl
        const buttons = !!(s && s.playing !== undefined) || !!(h && h.player), strip = !!s || !!own || !!(h && h.nodes.length && h.nodes[0].audio)
        return buttons || strip ? {buttons: buttons, strip: strip} : null
    }
    function deckTall(i) { const p = deckParts(i); return p ? (p.buttons + p.strip) * (Px.at(28) + Px.gap) : 0 }
    function deck(item) {
        const next = Object.assign({}, decks)
        if (next[item.key]) delete next[item.key]; else next[item.key] = true
        decks = next
        if (next[item.key] && item.kind === "tab" && online) send("sound", {id: item.id})
        refresh()
    }
    // A page that starts to be heard is asked once for its player; the extension then tells every change.
    property var askedSound: ({})
    function askSounds() { for (const t of tabs) if (t.audible && !t.sound && askedSound[t.id] !== t.url) { askedSound[t.id] = t.url; send("sound", {id: t.id}) } }
    // While a strip is dragged, only the last value counts: one at a time, the next one 40 ms later.
    property var soundNext: null
    function setSound(tab, what) {
        const t = tabs.find(t => t.id === tab), s = t && t.sound
        if (s) {
            const now = Object.assign({}, s)
            if (what.volume !== undefined) { now.volume = what.volume; if (what.volume > 0) now.muted = false }
            if (what.mute !== undefined) now.muted = what.mute
            if (s.at) { now.at = Date.now(); now.time = what.time !== undefined ? what.time : s.playing ? s.time + (now.at - s.at) / 1000 * (s.rate || 1) : s.time }
            if (what.play !== undefined) now.playing = what.play
            tabs = tabs.map(o => o === t ? Object.assign({}, t, {sound: now}) : o); refresh()
        }
        if (soundNext && soundNext.id !== tab) sendSound()
        soundNext = Object.assign(soundNext || {id: tab}, what)
        if (!soundTimer.running) { soundTimer.start(); sendSound() }
    }
    function sendSound() { const s = soundNext; soundNext = null; if (s && online) send("sound", s); return !!s }
    Timer { id: soundTimer; interval: 40; onTriggered: if (root.sendSound()) restart() }
    function settleNote(n) { fresh = fresh.filter(id => id !== n.id); if (n.transient) n.expire() }
    LazyLoader {
        id: server; active: root.personal
        NotificationServer {
            bodySupported: true; actionsSupported: true; imageSupported: true; persistenceSupported: true
            onNotification: n => {
                n.tracked = true
                root.came = Object.assign({}, root.came, {[n.id]: Date.now()})
                if (!root.quiet || n.urgency === NotificationUrgency.Critical) root.fresh = root.fresh.filter(id => id !== n.id).concat([n.id])
                const old = trackedNotifications.values
                if (old.length > 60) old[0].expire()
            }
        }
    }

    // ---- Keyboard shortcuts (keys are set in hyprland.lua) -------------------------------
    // Several quick presses continue from the last row asked for, not from the one on screen.
    property string stepped: ""
    readonly property var rows: items
    // Those that take the main part of the screen, one after the other.
    readonly property var pages: items.filter(i => i.kind !== "gap" && !i.low && !i.hover)
    Timer { id: stepping; interval: 400; onTriggered: root.stepped = "" }
    function step(by) {
        const now = backItem(), next = Logic.neighbour(pages, stepped || (now ? now.key : ""), by)
        if (!next) return
        stepped = next.key; stepping.restart(); open(next)
    }
    function shift(by) { const now = currentItem(); if (now) rearrange(now, Logic.shifted(rows, now.key, by)) }
    // To the place shown by its number.
    // An empty place is simply taken, and the old one stays empty.
    function placeAt(index, item) {
        const now = item || currentItem()
        if (!now) return
        if (!rows[index] || rows[index].kind === "gap") return now.view === null ? rearrange(now, Logic.swapped(pad(index), now.key, index)) : undefined
        const keys = rows.map(r => r.key).filter(k => k !== now.key)
        keys.splice(index, 0, now.key); rearrange(now, keys)
    }
    function rearrange(item, keys) {
        order = keys.concat(order.filter(k => !keys.includes(k)))
        if (item.kind === "tab") setting("move_tab", {id: item.id, index: Logic.tabIndex(all, order, item)})
        refresh(); arrange()
    }
    function resizeStep(by) {
        const line = dividers.find(l => l.vertical)
        if (line) { resizePane(line, Logic.nextRatio((line.at - line.from) / line.size, by)); settled.restart() }
    }
    component Key: GlobalShortcut { appid: "vanta" }
    Key { name: "open"; onPressed: root.choosing && root.listing ? root.endEdit() : root.edit(true) }
    // The Windows key alone, told on release: a short press opens the list, holding it shows the row numbers.
    property bool numbers: false
    property double heldSince: 0
    Timer { id: numbersEnd; interval: 10000; onTriggered: root.numbers = false }
    Key { name: "hold"; onPressed: { root.heldSince = Date.now(); root.numbers = true; numbersEnd.restart() } onReleased: root.numbers = false }
    Key { name: "super"; onReleased: { const short = Date.now() - root.heldSince < 300; root.numbers = false; if (short) root.choosing && root.listing ? root.endEdit() : root.edit(true) } }
    Key { name: "clipboard"; onPressed: root.show("clipboard") }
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
    Key { name: "settings"; onPressed: root.show("settings") }
    Key { name: "keys"; onPressed: root.show("keys") }
    Key { name: "undo"; onPressed: root.undoClose() }
    Key { name: "click"; onPressed: root.clicked() }
    Key { name: "louder"; onPressed: { root.nudgeSound(1); root.slideOpen("sound", true) } }
    Key { name: "quieter"; onPressed: { root.nudgeSound(-1); root.slideOpen("sound", true) } }
    Key { name: "brighter"; onPressed: { root.nudgeLight(1); root.slideOpen("light", true) } }
    Key { name: "darker"; onPressed: { root.nudgeLight(-1); root.slideOpen("light", true) } }
    Key { name: "float"; onPressed: root.toggleFloat() }
    Key { name: "floatpage"; onPressed: { const now = root.currentItem(); if (now) now.hover ? root.floatBack(now) : root.floatOut(now) } }
    Key { name: "floatmove"; onPressed: root.grabStart("", "move"); onReleased: root.grabEnd() }
    Key { name: "floatsize"; onPressed: root.grabStart("", "rb"); onReleased: root.grabEnd() }
    Key { name: "low"; onPressed: root.lowToggle() }
    Key { name: "spacenext"; onPressed: root.nextSpace(1) }
    Key { name: "spaceprevious"; onPressed: root.nextSpace(-1) }
    Instantiator { model: 9; delegate: Key { required property int index; name: "row" + (index + 1); onPressed: root.goPlace(index) } }
    Instantiator { model: 9; delegate: Key { required property int index; name: "place" + (index + 1); onPressed: root.placeAt(index) } }
    property var shortcuts: []

    property int brightness: -1
    function setLight(v) { brightness = v; ask("light", {value: Math.round(v)}) }
    // ---- Sound and light in the last line: "sound", "light" or nothing. The strip leaves when it is no longer used.
    property string slide: ""
    property bool slideTyping: false
    property bool slideBrief: false
    function slideOpen(what, brief) { if (!expanded) return; slideBrief = !!brief && (slide === "" || slideBrief); slide = what; slideEnd.interval = brief ? 1500 : 2500; slideEnd.restart() }
    Timer { id: slideEnd; onTriggered: if (root.slideTyping || lightStrip.held || soundStrip.held || !root.slideBrief && footOver.hovered) restart(); else root.slide = "" }
    // A click opens the strip and closes it, pressing and pulling to the left sets it in one movement, the wheel too.
    component SlideTool: Tool {
        id: button
        property string what
        property var strip
        property bool pulled: false
        signal other()
        signal step(int by)
        size: 16; on: root.slide === what; preventStealing: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: pulled = false
        onPositionChanged: mouse => {
            if (!(pressedButtons & Qt.LeftButton) || !pulled && mouse.x > -6) return
            if (!pulled) { pulled = true; root.slideOpen(what) }
            Qt.callLater(() => strip.slideTo(button.mapToItem(strip, mouse.x, 0).x))
        }
        onClicked: mouse => mouse.button === Qt.RightButton ? other() : pulled ? undefined : root.slide === what && !root.slideBrief ? root.slide = "" : root.slideOpen(what)
        onWheel: wheel => { root.slideOpen(what, true); step(wheel.angleDelta.y > 0 ? 1 : -1) }
    }
    // Keys of the keyboard: the same steps as the strips, down to 1 %, then silence.
    function nudgeLight(by) { if (brightness >= 0) setLight(Math.max(1, Math.min(100, Logic.stepped(brightness, by, 5)))) }
    function nudgeSound(by) {
        const a = sink && sink.audio
        if (!a) return
        const now = Math.round(a.volume * 100)
        if (a.muted) { if (by > 0) a.muted = false; return }
        if (by < 0 && now <= 1) { a.muted = true; return }
        a.volume = Math.max(1, Math.min(100, Logic.stepped(now, by, 5))) / 100
    }
    // Light under the keys, when the keyboard has one: {device, value, max}
    property var keyLight: null
    function setKeyLight(v) { if (!keyLight) return; keyLight = Object.assign({}, keyLight, {value: v}); ask("keys", {value: v}) }

    // ---- System ------------------------------------------------------------------------
    property bool sizing: false
    // Up to half of the screen.
    readonly property real barMost: Math.max(240, Math.round((panel.screen ? panel.screen.width : 1280) / 2))
    function sizeBar(w) {
        if (expanded !== w >= 110) { page = ""; endEdit(); expanded = w >= 110 }
        if (expanded) barWidth = Math.abs(w - 240) <= 12 ? 240 : Math.round(Math.max(180, Math.min(barMost, w)))
    }
    function toggle() { expanded = !expanded; page = ""; endEdit(); setting("set_bar", {compact: !expanded}) }
    function night(k) { kelvin = k; run(k === 6500 ? ["hyprctl","hyprsunset","identity"] : ["hyprctl","hyprsunset","temperature",String(k)]) }
    // Asks once more before the session stops.
    function power(action) { if (pendingPower === action) { pendingPower = ""; turnOff(action) } else pendingPower = action }
    // The rows close one by one while the computer stops: what is remembered must not change any more.
    // Chrome stops as at the end of a session, then opens its pages again. Its rows wait for it, pins and places included.
    function restartChrome() {
        if (closing || starting || chromeStop.running) return
        page = ""; endEdit(); note(); keep()
        closing = true; reallyClosing.restart()
        const w = windows.find(Logic.isChrome); chromeStop.pid = w ? w.pid : 0; chromeStop.running = true
    }
    Process {
        id: chromeStop
        // The one whose windows are here, never another Chrome.
        property int pid: 0
        command: ["sh", "-c", 'p=$0; [ "$p" -gt 1 ] || exit 0; kill "$p"; for i in $(seq 150); do kill -0 "$p" 2>/dev/null || exit 0; sleep .1; done; exit 1', String(pid)]
        onExited: code => { root.closing = false; reallyClosing.stop(); if (code) return; root.soon = true; root.ask("away"); chromeStart.restart() }
    }
    Timer { id: chromeStart; interval: 300; onTriggered: root.run([Quickshell.env("VANTA_CHROME_BIN") || "google-chrome-stable", "--restore-last-session"]) }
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

    // One small program does everything outside of the drawing: the link with Chrome, the light, the state of the
    // system, the icons of old programs. start.sh gives its place.
    Process {
        id: service
        command: [Quickshell.env("VANTA_SERVICE") || Quickshell.shellDir + "/../service/target/release/vanta-service"]
        running: true; stdinEnabled: true
        stdout: SplitParser { onRead: line => root.served(line) }
        onExited: { root.oldTray = []; serviceRestart.restart() }
    }
    Timer { id: serviceRestart; interval: 1000; onTriggered: service.running = true }
    function ask(op, data) { service.write(JSON.stringify(Object.assign({op: op}, data || {})) + "\n") }
    function served(line) {
        let m
        try { m = JSON.parse(line) } catch(e) { return console.warn(e) }
        if (m.tray) oldTray = m.tray.filter(i => i.icon)
        if (m.light !== undefined && m.light !== null) brightness = m.light
        if (m.keys) keyLight = m.keys
        if (m.status) status = m.status
    }
    property string windowsText: ""
    function readWindows() {
        hypr.ask("j/clients", text => {
            if (text === windowsText) return
            try { windows = trayMenus(JSON.parse(text)); windowsText = text; refresh(); welcome(); gridFit(); arrange(); pushOut(); settleFloats() } catch(e) { console.warn(e) }
        })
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
    Timer { interval: 3000; running: root.personal && root.page === "settings"; repeat: true; onTriggered: root.ask("status") }

    IpcHandler {
        target: "vanta"
        function toggle(): void { root.toggle() }
        function url(): void { root.edit(false) }
        // From a program (vanta-open): this page, in its own tab when it is already open.
        function page(url: string): string { return root.openPage(url) ? "ok" : "no" }
        function search(): void { root.edit(true) }
        function pane(): void { root.newPane() }
        function split(): void { root.splitToggle() }
        function close(): void { root.closeCurrent() }
        function merge(): void { root.send("merge_panes") }
        function night(): void { root.night(root.kelvin === 6500 ? 3000 : 6500) }
        function settings(): void { root.show("settings") }
        function keys(): void { root.show("keys") }
    }

    PanelWindow {
        id: panel
        // Everything is placed in whole pixels of the screen (Px), whatever its zoom. The new one is taken a moment later:
        // Qt walks through every item while it changes, and stops the whole bar if one of them moves under its feet.
        readonly property real scaleNow: devicePixelRatio
        onScaleNowChanged: Qt.callLater(takeScale)
        Component.onCompleted: takeScale()
        function takeScale() { if (devicePixelRatio > 0) Px.dpr = devicePixelRatio }
        // Between two blocks: one pixel, two only from a zoom of 200 % or on a very dense screen, and so on.
        Binding { target: Px; property: "gap"; value: { const mm = panel.screen ? panel.screen.physicalPixelDensity : 0; return Math.max(1, Math.floor(Px.dpr + .01), Math.min(4, Math.round(.16 * (mm > 1 ? mm * Px.dpr : 6)))) / Px.dpr } }
        anchors { left: true; top: true; bottom: true }
        implicitWidth: root.expanded ? Math.min(root.barWidth, root.barMost) : 32
        exclusiveZone: implicitWidth
        // Its background leaves a hole where the page at the bottom lies: seen and clicked through it.
        color: "transparent"
        mask: root.lowOpen ? holed : null
        Region { id: holed; width: panel.width; height: panel.height; Region { y: Math.ceil(root.lowTop); width: Math.floor(root.lowWide); height: Math.floor(root.lowTop + root.lowTall) - Math.ceil(root.lowTop); intersection: Intersection.Subtract } }
        Rectangle { width: parent.width; height: root.lowOpen ? root.lowTop : parent.height; color: "#0b0b0e" }
        Rectangle { visible: root.lowOpen; y: root.lowTop + root.lowTall; width: parent.width; height: parent.height - y; color: "#0b0b0e" }
        Rectangle { visible: root.lowOpen; x: root.lowWide; y: root.lowTop; width: Px.gap; height: root.lowTall; color: "#0b0b0e" }
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta"
        // The sidebar only takes the keyboard while something is typed in it.
        // Taken firmly at first (also from a shortcut), then kept only until something else is clicked.
        WlrLayershell.keyboardFocus: !needs ? WlrKeyboardFocus.None : taking ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.OnDemand
        property bool taking: false
        readonly property bool needs: root.editing || root.page !== ""
        onNeedsChanged: { taking = needs; if (needs) taken.restart() }
        function holdKeyboard() { taking = true; taken.restart() }
        Timer { id: taken; interval: 150; onTriggered: panel.taking = false }
        Item { id: keepFocus; Keys.onEscapePressed: root.leavePage() }
        // A press outside of what is being typed, or above a panel, leaves it and still reaches what is under the pointer.
        Item {
            id: catcher
            z: 5; anchors.fill: parent
            PointHandler {
                acceptedButtons: Qt.AllButtons
                onActiveChanged: {
                    if (!active) return Qt.callLater(() => { if (root.paged && root.page === "" && !root.editing) root.endEdit() })
                    const p = point.pressPosition, f = catcher.Window.activeFocusItem, q = f ? f.mapFromItem(catcher, p.x, p.y) : null
                    if (root.editing && q && !(q.x >= 0 && q.y >= 0 && q.x < f.width && q.y < f.height) && (f.loose || root.page === "" && !root.choosing)) { if (root.page === "") root.paged = true; root.editing = false; keepFocus.forceActiveFocus() }
                    if (root.page !== "" && p.y > foot.height && p.y < sheet.mapToItem(null, 0, 0).y) root.page = ""
                }
            }
        }


        // The same line runs between the bar and what is on its right.
        Column {
            id: head
            width: parent.width - Px.gap

            // Date, state and tools, always on one line: the date gives up its last words when room is short.
            // Light and sound open their strip on the left of their button, over the rest of the line.
            Cells {
                id: foot
                width: parent.width
                readonly property bool open: root.slide !== ""
                // A little larger than the rest; narrower when the bar is.
                readonly property int cell: !root.expanded ? 28 : panel.width < 320 ? 30 : 36
                readonly property int tall: root.expanded ? 36 : 22
                down: !root.expanded
                HoverHandler { id: footOver }
                Level {
                    id: lightStrip
                    visible: root.slide === "light"
                    // Night light.
                    glyph: root.kelvin === 6500 ? "\uf186" : "\uf185"; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500)
                    value: Math.max(1, root.brightness); onPicked: v => { root.setLight(v); slideEnd.restart() }
                    onTyping: on => { root.slideTyping = on; root.typing(on); slideEnd.restart() }
                }
                Level {
                    id: soundStrip
                    readonly property var audio: root.sink ? root.sink.audio : null
                    visible: root.slide === "sound"
                    // The sound of each application.
                    glyph: "\uf141"; onTapped: { root.slide = ""; root.show("sound") }
                    off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
                    onPicked: v => { audio.muted = false; audio.volume = v / 100; slideEnd.restart() }
                    onTyping: on => { root.slideTyping = on; root.typing(on); slideEnd.restart() }
                }
                MouseArea {
                    id: dateHit
                    visible: !foot.open
                    property real share: 1
                    implicitHeight: foot.tall; hoverEnabled: true
                    onClicked: root.show("clock")
                    Rectangle { anchors.fill: parent; color: root.page === "clock" ? "#2b2b33" : dateHit.containsMouse ? "#212127" : "#1c1c21" }
                    FontMetrics { id: dateSize; font.pixelSize: 14 }
                    Text {
                        anchors.fill: parent; leftPadding: root.expanded ? 8 : 0; horizontalAlignment: root.expanded ? Text.AlignLeft : Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
                        text: root.expanded ? Logic.shorter(root.clockText, dateHit.width - 10, t => dateSize.advanceWidth(t)) : Qt.formatDateTime(clock.date, "HH:mm"); textFormat: Text.PlainText
                        color: dateHit.containsMouse || root.page === "clock" ? "#ffffff" : root.ink; font { pixelSize: root.expanded ? 14 : 10; features: ({tnum: 1}) }
                    }
                }
                // One block of their own: what comes later stays at this place.
                Cells {
                    property real own: root.tray.length * foot.cell + (root.tray.length - 1) * Px.gap
                    visible: root.tray.length > 0 && !foot.open; share: 0; down: foot.down
                    Repeater {
                        model: ScriptModel { values: root.tray; objectProp: "key" }
                        delegate: MouseArea {
                            id: trayCell
                            required property var modelData
                            implicitWidth: foot.cell; implicitHeight: foot.tall; hoverEnabled: true
                            acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                            onClicked: mouse => root.trayPress(modelData, mouse.button, trayCell)
                            Rectangle { anchors.fill: parent; color: trayCell.pressed ? "#3a3a42" : trayCell.containsMouse ? "#2b2b33" : "#1c1c21" }
                            Icon { anchors.centerIn: parent; width: 18; height: 18; sourceSize: Qt.size(32, 32); source: trayCell.modelData.icon }
                        }
                    }
                }
                MouseArea {
                    id: chargeHit
                    readonly property color ink: root.page === "battery" || containsMouse || root.unplugged && root.charge <= 15 ? "#ffffff" : "#8b8b94"
                    visible: root.hasBattery && !foot.open; hoverEnabled: true
                    implicitHeight: foot.tall; implicitWidth: Math.max(foot.cell, chargeRow.implicitWidth + 8)
                    onClicked: root.show("battery")
                    Rectangle { anchors.fill: parent; color: root.page === "battery" ? "#2b2b33" : chargeHit.containsMouse ? "#212127" : "#1c1c21" }
                    Row {
                        id: chargeRow
                        anchors.centerIn: parent
                        spacing: 2
                        // Held at its limit, the plug alone says it all.
                        Text { visible: root.powerState === "held"; anchors.verticalCenter: parent.verticalCenter; text: "\uf1e6"; color: "#d4d4da"; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: root.expanded ? 15 : 12 } }
                        // The level is the picture, the number is written on it.
                        Item {
                            visible: root.powerState !== "held"; anchors.verticalCenter: parent.verticalCenter; width: 25; height: 13
                            Rectangle { width: 23; height: 13; color: "transparent"; border { width: 1; color: chargeHit.ink } }
                            Rectangle { x: 23; y: 4; width: 2; height: 5; color: chargeHit.ink }
                            Rectangle { x: 2; y: 2; height: 9; width: Math.max(1, Math.round(19 * Math.min(100, root.charge) / 100)); color: "#4a4a53" }
                            Row {
                                x: Math.round((23 - width) / 2); height: 13; spacing: 1
                                Text { visible: root.powerState === "charging"; height: 13; verticalAlignment: Text.AlignVCenter; text: "\uf0e7"; color: "#ffffff"; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 7 } }
                                Text { height: 13; verticalAlignment: Text.AlignVCenter; text: root.charge; color: "#ffffff"; font { pixelSize: 9; weight: Font.Bold; features: ({tnum: 1}) } }
                            }
                        }
                    }
                }
                Tool { visible: root.personal && !foot.open; implicitWidth: foot.cell; size: root.expanded ? 15 : 12; glyph: root.quiet ? "\uf1f6" : "\uf0f3"; badge: root.notes.length || ""; on: root.page === "notes" || root.notes.length > 0; onClicked: root.show("notes") }
                Tool { visible: root.expanded && root.personal && !foot.open; implicitWidth: foot.cell; size: root.expanded ? 15 : 12; glyph: "\uf0ea"; on: root.page === "clipboard"; onClicked: root.show("clipboard") }
                SlideTool { implicitWidth: foot.cell; implicitHeight: foot.tall; what: "light"; strip: lightStrip; visible: root.expanded && root.personal && root.brightness >= 0; glyph: root.kelvin === 6500 ? "\uf185" : "\uf186"; onOther: root.night(root.kelvin === 6500 ? 3000 : 6500); onStep: by => root.nudgeLight(by) }
                SlideTool { implicitWidth: foot.cell; implicitHeight: foot.tall; what: "sound"; strip: soundStrip; visible: root.expanded && root.personal && !!soundStrip.audio; glyph: !soundStrip.audio || soundStrip.audio.muted ? "\uf6a9" : soundStrip.audio.volume < .34 ? "\uf026" : soundStrip.audio.volume < .67 ? "\uf027" : "\uf028"; onOther: soundStrip.audio.muted = !soundStrip.audio.muted; onStep: by => root.nudgeSound(by) }
                // Folded, there is no room for a strip: only the night light.
                Tool { visible: !root.expanded || !root.personal || root.brightness < 0; implicitWidth: foot.cell; size: root.expanded ? 15 : 12; glyph: "\uf186"; on: root.kelvin !== 6500; onClicked: root.night(root.kelvin === 6500 ? 3000 : 6500) }
                Tool { implicitWidth: foot.cell; size: root.expanded ? 15 : 12; glyph: "\uf1de"; on: root.page === "settings"; onClicked: root.show("settings") }
                // Folding is in the settings; unfolding has to be here.
                Tool { visible: !root.expanded; implicitWidth: foot.cell; size: root.expanded ? 15 : 12; glyph: "\uf101"; onClicked: root.toggle() }
            }
            Item { width: 1; height: Px.gap }
            // The most used actions, under it: five equal cells that never move.
            // This page on the left, something new on the right.
            Grid {
                id: cells
                readonly property int count: root.personal ? 5 : 4
                function edge(i) { return Math.round(i * (Math.floor(head.width * Px.dpr) + Px.gap * Px.dpr) / count) / Px.dpr }
                function cell(i) { return root.expanded ? cells.edge(i + 1) - cells.edge(i) - Px.gap : head.width }
                columns: root.expanded ? count : 1; spacing: Px.gap; bottomPadding: Px.gap
                Tool { width: cells.cell(0); height: Px.at(40); size: 15; glyph: "\uf060"; enabled: !!root.activeTab; onClicked: root.send("go_back", root.here) }
                Tool { width: cells.cell(1); height: Px.at(40); size: 15; glyph: "\uf061"; enabled: !!root.activeTab; onClicked: root.send("go_forward", root.here) }
                Tool { width: cells.cell(2); height: Px.at(40); size: 15; glyph: root.loading ? "\uf00d" : "\uf2f9"; enabled: !!root.activeTab; onClicked: root.loading ? root.stopLoading() : root.reload() }
                Tool { width: cells.cell(3); height: Px.at(40); size: 17; glyph: "\u002b"; onClicked: { if (!root.expanded) { root.expanded = true; root.foldBack = true } root.newPage() } }
                Tool { visible: root.personal; width: cells.cell(4); height: Px.at(40); size: 15; glyph: "\uf120"; onClicked: root.terminal([]) }
                Tool { visible: !root.expanded; width: cells.cell(0); height: Px.at(40); size: 15; glyph: "\uf002"; onClicked: root.edit(true) }
            }

            // Address, and everything that can be opened. While editing, the full address unfolds.
            Item {
                visible: root.expanded
                width: parent.width; height: root.naming ? nameField.height : address.height
                Field {
                    id: nameField
                    visible: !!root.naming; width: parent.width - (leaver.visible ? leaver.width : 0); height: Px.at(36)
                    hint: root.naming ? root.naming.hint : ""
                    onAccepted: { const n = root.naming, t = text.trim(); root.endEdit(); if (n && t) n.done(t) }
                    Keys.onEscapePressed: root.endEdit()
                }
                Field {
                    id: address
                    glyph: "\uf002"
                    visible: !root.naming
                    width: parent.width - (leaver.visible ? leaver.width : 0)
                    height: Px.at(root.editing ? Math.min(120, Math.max(36, contentHeight + 16)) : 36)
                    wrapMode: TextInput.WrapAnywhere
                    hint: root.talking ? (root.talk.busy ? "" : "Ask more…") : root.choosing || root.editing && focus ? "App, page, file, question?" : root.activeTab ? Logic.shortUrl(root.activeTab.url) || "Go to…" : "Go to…"
                    hintColor: root.activeTab && !root.editing ? "#c4c4cc" : "#8b8b94"
                    onActiveFocusChanged: if (activeFocus && !root.editing) root.edit(false)
                    onTextEdited: root.query = text.trim()
                    // What Enter will do, after the typed letters. The right arrow writes it.
                    readonly property var next: root.choosing && root.query !== "" ? root.choices[root.choice] || null : null
                    readonly property string rest: !next || next.search || next.key === "web" || next.kind === "sum" ? "" : next.rest || " — " + (next.kind === "web" ? next.value || Logic.shortUrl(next.url) : next.text)
                    Text {
                        visible: address.rest !== "" && address.cursorPosition === address.length && address.selectedText === "" && address.contentHeight < 24
                        x: address.cursorRectangle.x + 1; width: Math.max(0, address.width - x - 4); height: 36
                        verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText
                        text: address.rest; color: "#77777f"; font.pixelSize: address.font.pixelSize
                    }
                    onAccepted: root.submit()
                    Keys.onEscapePressed: root.endEdit()
                    Keys.onPressed: event => {
                        if ((event.key === Qt.Key_Right || event.key === Qt.Key_End) && next && next.rest && cursorPosition === length && selectedText === "") { text = text.trim() + next.rest; root.query = text; event.accepted = true; return }
                        const by = event.key === Qt.Key_Down || event.key === Qt.Key_Tab ? 1 : event.key === Qt.Key_Up || event.key === Qt.Key_Backtab ? -1 : 0
                        if (!by || !root.choosing) return
                        root.choice = Math.max(0, Math.min(root.choices.length - 1, root.choice + by))
                        event.accepted = true
                    }
                    Connections { target: root; function onEditingChanged() { if (!root.editing) address.text = "" } }
                }
                // Always at the same place: one click leaves, whatever was being done.
                Glyph { id: leaver; visible: root.editing && (address.focus || nameField.focus); anchors.right: parent.right; width: 40; height: parent.height; size: 14; glyph: "\uf00d"; idle: "#c4c4cc"; onClicked: root.endEdit(); Rectangle { anchors.fill: parent; z: -1; color: address.ground } }
            }

            // Spaces: only there once a second one exists. A row can be dropped on a name.
            Cells {
                id: spaceRow
                visible: root.spaces.length > 1 && !root.choosing
                width: parent.width; height: implicitHeight
                Repeater {
                    model: root.expanded ? root.spaces : root.spaces.filter(s => s.id === root.space)
                    delegate: Line {
                        id: spaceName
                        required property var modelData
                        readonly property bool current: modelData.id === root.space
                        centered: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        text: root.expanded ? modelData.name : modelData.name.slice(0, 2); on: current || root.overSpace === modelData.id
                        onClicked: mouse => mouse.button === Qt.RightButton ? root.openMenu({space: modelData}, spaceName) : root.expanded ? root.goSpace(modelData.id) : root.nextSpace(1)
                        onWheel: wheel => root.nextSpace(wheel.angleDelta.y > 0 ? -1 : 1)
                        Rectangle { visible: spaceName.current || root.overSpace === spaceName.modelData.id; width: parent.width; height: 2; anchors.bottom: parent.bottom; color: root.overSpace === spaceName.modelData.id ? "#8b8b94" : root.accent }
                    }
                }
            }
            // The line under the field or the spaces.
            Item { width: 1; height: Px.gap }
        }
        Item {
            id: body
            anchors { left: parent.left; right: parent.right; rightMargin: Px.gap; top: head.bottom; bottom: parent.bottom }

            // Everything that is open
            ListView {
                id: list
                visible: !root.choosing
                anchors { left: parent.left; right: parent.right; top: parent.top; bottom: bottom.top }
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: ScriptModel { values: root.listed; objectProp: "key" }
                // Pages shown together are drawn as on the screen: the first of them takes the height of the whole group, the
                // others none, and each cell is laid at its place in it.
                delegate: Item {
                    id: spot
                    required property var modelData
                    required property int index
                    readonly property var cell: root.cells[modelData.key] || null
                    readonly property Item face: row
                    width: ListView.view.width; height: cell ? cell.head ? cell.all : 0 : row.height
                MouseArea {
                    id: row
                    readonly property var modelData: spot.modelData
                    readonly property int index: spot.index
                    readonly property var cell: spot.cell
                    readonly property bool merging: root.mergeKey === modelData.key
                    readonly property bool dragged: !!root.drag && root.drag.key === modelData.key
                    readonly property string picture: modelData.kind === "gap" ? "" : modelData.kind === "tab" ? root.favicon(modelData.icon) : root.iconFor(modelData.app)
                    readonly property bool vacant: modelData.kind === "gap"
                    readonly property bool here: vacant && root.blank && root.gapAt === modelData.key
                    readonly property bool numbered: root.numbers && modelData.place < 9 || vacant
                    property real pressY: 0
                    x: cell ? cell.x : 0; y: cell ? cell.y - (cell.head ? 0 : cell.all) : 0
                    width: cell ? cell.w : parent.width
                    // Its own line, then what it plays when that is unfolded.
                    readonly property var parts: root.deckParts(modelData)
                    readonly property real deckTall: root.deckTall(modelData)
                    readonly property real tall: height - deckTall
                    readonly property var sounding: root.heard.rows[modelData.key] || null
                    readonly property string sketch: cell ? "" : Logic.sketch(modelData, root.windows)
                    height: cell ? cell.h : root.rowHeight + deckTall
                    opacity: dragged ? .35 : 1
                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                    preventStealing: true
                    onPressed: mouse => pressY = mouse.y
                    onPositionChanged: mouse => {
                        if (!(pressedButtons & Qt.LeftButton) || vacant) return
                        if (!root.drag && Math.abs(mouse.y - pressY) > 6) root.drag = modelData
                        if (root.drag) { const out = mapToItem(null, mouse.x, mouse.y); root.dragOut = out.x > panel.width + 30 && !modelData.hover ? {x: root.screenOf.x + out.x, y: root.screenOf.y + out.y} : null; const p = mapToItem(spaceRow, mouse.x, mouse.y), l = mapToItem(list, mouse.x, mouse.y); root.dragMove(l.y, spaceRow.visible && p.y >= 0 && p.y < spaceRow.height && p.x >= 0 && p.x < spaceRow.width ? root.spaces[Math.floor(p.x / spaceRow.width * root.spaces.length)].id : "", l.x) }
                    }
                    onReleased: mouse => {
                        if (root.drag) return root.dragEnd()
                        if (!containsMouse) return
                        if (mouse.button === Qt.LeftButton) modelData.hover && modelData.active ? root.hideFloat(modelData) : root.open(modelData)
                        else if (mouse.button === Qt.MiddleButton) root.close(modelData)
                        else if (!vacant) root.openMenu(modelData, row)
                    }
                    onCanceled: root.cancelDrag()
                    HoverHandler { id: hover }
                    // Where the page is, when it is not alone on the screen: a small map with its own part lit. A click
                    // on the map gives it the whole screen again.
                    MouseArea {
                        id: map
                        visible: root.expanded && row.sketch !== "" && !row.vacant
                        x: root.pictured ? 30 : 5; width: 42; height: row.tall - Px.gap
                        hoverEnabled: true; enabled: !row.modelData.born
                        onClicked: row.modelData.low ? root.lowEnd() : row.modelData.hover ? root.floatBack(row.modelData) : root.separate(row.modelData)
                        Repeater {
                            model: map.visible ? Logic.drawn(row.sketch, 28, 18, 1) : []
                            delegate: Rectangle {
                                required property var modelData
                                x: Px.at(7 + modelData.x); y: Px.at((map.height - 18) / 2 + modelData.y); width: Px.at(modelData.w); height: Px.at(modelData.h)
                                color: !modelData.mine ? "#44444d" : map.containsMouse || row.modelData.shown ? "#ffffff" : "#8b8b94"
                                Rectangle { visible: modelData.mine && (!!row.modelData.low || row.modelData.hover); z: -1; anchors { fill: parent; margins: -Px.gap } color: "#151519" }
                            }
                        }
                    }
                    Loader {
                        id: deck
                        y: row.tall; width: parent.width
                        active: !!row.parts
                        sourceComponent: Deck {
                            buttons: !!row.parts && row.parts.buttons; strip: !!row.parts && row.parts.strip
                            tab: row.modelData.kind === "tab"; muted: !!row.modelData.muted; sound: row.modelData.sound || null
                            player: row.sounding ? row.sounding.player : null; nodes: row.sounding ? row.sounding.nodes : []
                            onTold: what => root.setSound(row.modelData.id, what)
                            onSilenced: root.send("mute_tab", {id: row.modelData.id})
                            onTyping: on => root.typing(on)
                        }
                    }
                    // Every row is a block of its own; pages shown together are one block. An empty place is a hole.
                    readonly property bool joined: !cell && (modelData.block === "first" || modelData.block === "middle")
                    Rectangle { z: -2; width: parent.width; height: row.tall - (row.joined && row.deckTall === 0 ? 0 : Px.gap); color: row.modelData.active || row.here ? "#2b2b33" : hover.hovered && !root.drag ? "#212127" : row.modelData.shown ? "#1e1e24" : row.vacant ? "transparent" : "#151519" }
                    // What is on screen has a white edge. Shown together: one continuous edge.
                    Rectangle { z: 1; width: 3; height: parent.height - (row.joined ? 0 : Px.gap); color: row.modelData.active || row.here ? root.accent : "#55555e"; visible: (row.modelData.shown || row.here) && (!row.cell || row.cell.left || row.modelData.active) }
                    Rectangle { z: 1; width: 3; height: parent.height - (row.joined ? 0 : Px.gap); color: "#3a3a42"; visible: row.modelData.block !== "" && !row.modelData.shown && (!row.cell || row.cell.left) }
                    // Filling line while a row is held over another one, then ready to merge.
                    Rectangle { anchors.fill: parent; color: "#33333c"; visible: row.merging; z: -1 }
                    Rectangle {
                        height: 2; anchors.bottom: parent.bottom; color: root.accent
                        visible: root.overKey === row.modelData.key
                        width: 0
                        onVisibleChanged: if (visible) fill.restart(); else { fill.stop(); width = 0 }
                        NumberAnimation on width { id: fill; running: false; from: 0; to: row.width; duration: 500 }
                    }
                    Icon { id: face; x: 10; y: Math.round((row.tall - Px.gap - 16) / 2); width: 16; height: 16; sourceSize: Qt.size(32, 32); source: row.picture; asynchronous: true; visible: root.pictured && !row.numbered; opacity: row.modelData.discarded ? .4 : 1 }
                    Text {
                        visible: root.pictured && face.status !== Image.Ready && !row.numbered
                        x: 10; width: 16; height: row.tall
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                        text: "\uf0ac"; color: "#55555e"
                        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 }
                    }
                    Text { visible: row.numbered && (root.pictured || row.vacant); x: 10; width: 16; height: row.tall; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.modelData.place + 1; color: row.vacant && !root.numbers && !row.here && !hover.hovered ? "#44444c" : "#ffffff"; font { pixelSize: 13; weight: Font.Bold } }
                    Text {
                        visible: root.expanded
                        height: row.tall
                        anchors { left: parent.left; leftMargin: map.visible ? map.x + map.width : root.pictured || row.vacant ? 35 : 12; right: tools.left; top: parent.top }
                        verticalAlignment: Text.AlignVCenter
                        text: row.merging ? (row.vacant ? "Put it here" : root.drag && row.modelData.view !== null && root.drag.view === row.modelData.view ? "Exchange them" : "Show together") : row.vacant ? "Empty" : row.modelData.title
                        elide: Text.ElideRight; textFormat: Text.PlainText
                        font.pixelSize: 14
                        color: row.modelData.shown || hover.hovered || row.merging || row.here ? root.ink : row.vacant ? "#44444c" : row.modelData.discarded ? "#6b6b75" : "#b4b4bc"
                    }
                    Row {
                        id: tools
                        visible: root.expanded
                        height: row.tall
                        anchors { right: parent.right; top: parent.top }
                        Glyph { visible: hover.hovered && !row.vacant && !row.modelData.locked && !row.modelData.low && !row.modelData.hover && !root.drag && (row.modelData.view !== null || !row.modelData.active); width: 26; height: parent.height; size: 12; on: row.modelData.view !== null; glyph: "\uf0db"; onClicked: root.beside(row.modelData) }
                        Glyph { visible: hover.hovered && !row.vacant && !row.modelData.locked && !row.modelData.low && !row.modelData.hover && !root.drag; width: 26; height: parent.height; size: 12; glyph: "\uf2d2"; onClicked: root.floatOut(row.modelData) }
                        // What it plays: unfolds the controls under the row.
                        Glyph { visible: root.personal && !row.vacant && (!!row.sounding || row.modelData.deck); width: 30; height: parent.height; size: 12; on: row.modelData.deck; idle: row.modelData.audible || !!row.sounding && row.sounding.nodes.length > 0 && row.modelData.kind === "window" ? "#c4c4cc" : "#6b6b75"; glyph: row.modelData.muted || row.modelData.sound && row.modelData.sound.muted ? "\uf6a9" : "\uf028"; onClicked: root.deck(row.modelData) }
                        // Without pictures the number takes the place of the cross.
                        Text { visible: !root.pictured && root.numbers && row.modelData.place < 9 && !row.vacant; width: 32; height: parent.height; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.modelData.place + 1; color: "#ffffff"; font { pixelSize: 14; weight: Font.Bold } }
                        Glyph { visible: !row.modelData.locked && (!row.vacant || hover.hovered) && !(root.numbers && !root.pictured && row.modelData.place < 9); width: 32; height: parent.height; size: 13; idle: hover.hovered ? "#c4c4cc" : "#55555e"; glyph: "\uf00d"; onClicked: root.close(row.modelData) }
                    }
                }
                }
                Text {
                    visible: root.expanded && !root.tabs.length
                    y: Math.max(list.contentHeight, 0) + 8; width: parent.width; padding: 8
                    wrapMode: Text.Wrap; font.pixelSize: 12; color: "#6b6b75"
                    text: root.online ? "Chrome is ready, with no window open." : root.windows.some(Logic.isChrome) ? "Connecting to Chrome…" : "Chrome is stopped. Open starts it again."
                }
                // Where the dragged row will land, and the row itself under the pointer.
                Rectangle { visible: !!root.drag && root.mergeKey === "" && root.overSpace === "" && !root.dragOut && !root.overLow; width: parent.width; height: 2; color: root.accent; y: { const at = list.itemAtIndex(root.dropIndex), last = list.itemAtIndex(list.count - 1); return Math.min(parent.height - 2, Math.max(0, (at ? at.y : last ? last.y + last.height : 0) - list.contentY - 1)) } z: 5 }
                Rectangle {
                    visible: !!root.drag; z: 6; width: parent.width; height: root.rowHeight; y: root.dragY - height / 2; color: "#e62b2b33"
                    Text { anchors.fill: parent; leftPadding: root.pictured ? 35 : 12; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText; text: !root.drag ? "" : root.dragOut ? "Float here" : root.drag.title; color: "#ffffff"; font.pixelSize: 12 }
                }
            }

            // What can be opened. Enter takes the marked row, arrows move the mark.
            ListView {
                id: results
                visible: root.choosing && !root.talking
                anchors { left: parent.left; right: parent.right; top: parent.top; bottom: bottom.top }
                clip: true; boundsBehavior: Flickable.StopAtBounds; spacing: Px.gap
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
                    width: ListView.view.width; height: Px.at(30)
                    text: modelData.action && modelData.action.power && root.pendingPower === modelData.action.id ? "Press Enter to confirm" : modelData.text; icon: picture
                    glyph: picture ? "" : modelData.action ? modelData.action.glyph : modelData.kind === "new" ? "\u002b" : modelData.kind === "ask" || modelData.kind === "talk" ? "\uf075" : modelData.kind === "file" ? (modelData.file.project ? "\uf121" : "\uf15b") : modelData.kind === "sum" ? "\uf1ec" : modelData.search ? "\uf002" : modelData.kind === "web" && modelData.key !== "web" ? "\uf1da" : "\uf0ac"
                    value: item ? (root.spaces.length > 1 && (root.spaces.find(s => s.id === root.homeOf[item.key]) || {}).name || "open") : modelData.file ? modelData.file.place.split("/").pop() : modelData.kind === "sum" ? "copy" : modelData.kind === "talk" ? "Claude" : modelData.kind === "web" ? modelData.value || "" : ready === null ? "" : ready ? "ready" : "stopped"
                    onClicked: root.choose(modelData)

                    Rectangle { z: -1; anchors.fill: parent; visible: row.index === root.choice; color: "#2b2b33"; Rectangle { width: 2; height: parent.height; color: root.accent } }
                }
            }

            Answer {
                visible: root.talking; anchors { left: parent.left; right: parent.right; top: parent.top; bottom: bottom.top }
                talk: root.talkShown ? root.talk : null
                onCopied: text => { root.endEdit(); root.run(["wl-copy", "--", text]) }
                onContinued: root.talkOn()
                onLinked: url => { if (/^https?:/.test(url)) { root.endEdit(); root.createTab(url) } }
            }

            // Everything below the list, from the bottom of the screen up.
            Stack {
            id: bottom
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            topPadding: Px.gap
            // Notifications have their own place at the bottom, and take none when there are none. A new one
            // is unfolded for a few seconds (the pointer holds it), then stays as one line until it is removed.
            Stack {
                id: zone
                readonly property var entries: !root.expanded || root.page === "notes" ? [] : root.page === "" ? root.notes.slice().reverse().slice(0, 3) : root.freshNotes.slice(0, 3)
                visible: entries.length > 0
                MouseArea {
                    id: zoneHead
                    visible: root.page === ""; height: Px.at(24); hoverEnabled: true
                    onClicked: root.show("notes")
                    Text { anchors { fill: parent; leftMargin: 8 } verticalAlignment: Text.AlignVCenter; text: "Notifications" + (root.notes.length > 3 ? " · " + root.notes.length : ""); color: zoneHead.containsMouse ? "#ffffff" : "#6b6b75"; font.pixelSize: 11 }
                    Glyph { anchors.right: parent.right; implicitWidth: 30; implicitHeight: 24; size: 11; glyph: "\uf1f8"; idle: "#6b6b75"; onClicked: root.notes.slice().forEach(n => n.dismiss()) }
                }
                Repeater {
                    model: ScriptModel { values: zone.entries }
                    delegate: Note {
                        id: fresh
                        required property var modelData
                        entry: modelData; age: root.age(modelData); small: !root.fresh.includes(modelData.id)
                        onOpened: root.openNote(modelData)
                        readonly property string text: modelData.summary + modelData.body
                        onTextChanged: if (life.running) life.restart()
                        Timer { id: life; interval: 8000; running: !fresh.small && !fresh.containsMouse && fresh.modelData.urgency !== NotificationUrgency.Critical; onTriggered: root.settleNote(fresh.modelData) }
                    }
                }
            }
            // The panel: as high as it needs, the open pages stay visible above it.
            Flickable {
                id: sheet
                visible: root.expanded && root.page !== ""
                // The page at the bottom leaves its place when there is not enough of it.
                readonly property real others: (zone.visible ? zone.height + Px.gap : 0) + (undo.visible ? undo.height + Px.gap : 0) + Px.gap * 4
                readonly property real most: Px.at(Math.min(panel.height * .76, body.height - others))
                readonly property real wanted: sheetPage.item ? sheetPage.item.implicitHeight : 0
                height: Px.at(Math.min(wanted, most))
                clip: true; boundsBehavior: Flickable.StopAtBounds; interactive: contentHeight > height
                contentHeight: sheetPage.implicitHeight
                Loader {
                    id: sheetPage
                    active: sheet.visible
                    width: sheet.width
                    onLoaded: if (item.room !== undefined) item.room = Qt.binding(() => sheet.most)
                    sourceComponent: ({settings: settingsPage, sound: soundPage, phone: phonePage, battery: batteryPage, clipboard: clipsPage, notes: notesPage, clock: clockPage, wifi: wifiPage, bluetooth: bluetoothPage, keys: keysPage})[root.page] || null
                }
                Component { id: wifiPage; Wifi { sub: root.cameFrom !== ""; onBack: root.show("settings"); onClosed: root.leavePage(); onTyping: on => root.typing(on); onMenu: (actions, source) => root.openMenu({actions: actions}, source); onAdvanced: { root.leavePage(); root.terminal(["-T", "Wi-Fi", "nmtui"]) } } }
                Component { id: bluetoothPage; Devices { sub: root.cameFrom !== ""; onBack: root.show("settings"); onClosed: root.leavePage(); onMenu: (actions, source) => root.openMenu({actions: actions}, source); onAdvanced: { root.leavePage(); root.run(["blueman-manager"]) } } }
                Component { id: soundPage; Sound { rest: root.heard.rest; sub: root.cameFrom !== ""; onBack: root.show("settings"); onClosed: root.leavePage(); onTyping: on => root.typing(on) } }
                Component { id: phonePage; Phone { sub: root.cameFrom !== ""; url: root.activeTab ? root.activeTab.url : ""; onBack: root.show("settings"); onClosed: root.leavePage(); onMenu: (actions, source) => root.openMenu({actions: actions}, source) } }
                Component { id: clockPage; Dates { format: root.clockFormat; write: root.clockWrite; onClosed: root.leavePage(); onTyping: on => root.typing(on); onChosen: format => root.setClock(format) } }
                Component { id: batteryPage; Power { battery: root.battery; unplugged: root.unplugged; onClosed: root.leavePage() } }
                Component { id: clipsPage; Clips { clips: root.clips; onClosed: root.leavePage(); onChosen: clip => root.clipPaste(clip); onForgotten: clip => root.clipForget(clip); onCleared: { root.clips = []; root.run([root.clipTool, "clear"]); root.leavePage() } } }
                // Every notification that was not removed
                Component {
                    id: notesPage
                    Stack {
                        id: notesList
                        property real room: 500
                        Head {
                            text: root.notes.length ? "Notifications" : "No notifications"; onClosed: root.leavePage()
                            Tool { width: Px.at(32); height: Px.at(32); glyph: root.quiet ? "\uf1f6" : "\uf0f3"; on: root.quiet; onClicked: root.quiet = !root.quiet }
                            Tool { width: Px.at(32); height: Px.at(32); visible: root.notes.length > 0; glyph: "\uf1f8"; onClicked: { root.notes.slice().forEach(n => n.dismiss()); root.leavePage() } }
                        }
                        ListView {
                            height: Math.min(contentHeight, notesList.room - y)
                            clip: true; boundsBehavior: Flickable.StopAtBounds; spacing: Px.gap
                            model: ScriptModel { values: root.notes.slice().reverse() }
                            delegate: Note { required property var modelData; width: ListView.view.width; entry: modelData; age: root.age(modelData); lines: 8; onOpened: root.openNote(modelData) }
                        }
                    }
                }
                // Keyboard shortcuts, read from the running configuration
                Component {
                    id: keysPage
                    Stack {
                        id: keysList
                        property real room: 500
                        Head { text: "Keyboard shortcuts"; sub: root.cameFrom !== ""; onBack: root.show("settings"); onClosed: root.leavePage() }
                        ListView {
                            height: Math.min(contentHeight, keysList.room - y)
                            clip: true; boundsBehavior: Flickable.StopAtBounds; spacing: Px.gap
                            model: root.shortcuts
                            delegate: Item {
                                required property var modelData
                                width: ListView.view.width; height: Px.at(24)
                                Rectangle { anchors.fill: parent; color: "#151519" }
                                Text { anchors { left: parent.left; right: combo.left; leftMargin: 8; rightMargin: 6; verticalCenter: parent.verticalCenter } text: parent.modelData.text; elide: Text.ElideRight; font.pixelSize: 11; color: "#c4c4cc" }
                                Text { id: combo; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } text: parent.modelData.keys; font.pixelSize: 11; color: "#8b8b94" }
                            }
                        }
                    }
                }
                Component {
                    id: settingsPage
                    Stack {
                        id: settings
                        component Tiles: Cells {
                            property string group
                            Repeater {
                                model: root.actions.filter(a => a.group === group)
                                delegate: Tile {
                                    required property var modelData
                                    readonly property bool asked: !!modelData.power && root.pendingPower === modelData.id
                                    glyph: modelData.glyph; on: !!modelData.on
                                    warn: asked; text: asked ? "Sure?" : modelData.tile
                                    onClicked: root.act(modelData)
                                }
                            }
                        }
                        Head { text: "Settings"; onClosed: root.leavePage()
                            Tool { width: Px.at(32); height: Px.at(32); glyph: "\uf11c"; onClicked: root.show("keys") }
                            Tool { width: Px.at(32); height: Px.at(32); glyph: "\uf100"; onClicked: { root.leavePage(); root.toggle() } }
                        }
                        // Only there when something is stopped and needs a hand.
                        Line { visible: !root.online; glyph: "\uf0ac"; text: "Chrome"; value: "start"; onClicked: root.startChrome("") }
                        Line { visible: root.personal && !root.terminalReady; glyph: "\uf120"; text: "Terminal"; value: "start"; onClicked: { terminalPoll.restart = true; terminalPoll.running = true } }
                        Line { visible: root.personal && root.status.drive === false; glyph: "\uf0c2"; text: "Google Drive"; value: "start"; onClicked: root.run(["systemctl", "--user", "restart", "rclone-drive.service"]) }
                        Repeater {
                            model: root.workspaces
                            delegate: Cells {
                                id: group
                                required property var modelData
                                Line { glyph: "\uf07c"; text: group.modelData.name; onClicked: root.send("restore_workspace", {name: group.modelData.name}) }
                                Tool { glyph: "\uf00d"; onClicked: root.setting("delete_workspace", {name: group.modelData.name}) }
                            }
                        }
                        Tiles { visible: root.personal; group: "link" }
                        Tiles { visible: root.personal; group: "take" }
                        Line { visible: !!root.sink; glyph: "\uf028"; text: "Sound"; value: root.sink ? root.sink.nickname || root.sink.description : ""; onClicked: root.show("sound") }
                        Caption { visible: !!root.keyLight; text: "Keyboard light" }
                        // Two or three levels are choices, more of them a strip.
                        Cells {
                            visible: !!root.keyLight && root.keyLight.max <= 4
                            Repeater {
                                model: root.keyLight && root.keyLight.max <= 4 ? root.keyLight.max + 1 : 0
                                delegate: Line { required property int index; centered: true; text: index === 0 ? "Off" : root.keyLight.max === 1 ? "On" : index === root.keyLight.max ? "Full" : root.keyLight.max === 2 ? "Low" : String(index); on: root.keyLight.value === index; onClicked: root.setKeyLight(index) }
                            }
                        }
                        Level { visible: !!root.keyLight && root.keyLight.max > 4; glyph: "\uf11c"; from: 0; onTyping: on => root.typing(on); value: root.keyLight ? root.keyLight.value / root.keyLight.max * 100 : 0; onTapped: root.setKeyLight(root.keyLight.value ? 0 : root.keyLight.max); onSettled: v => root.setKeyLight(Math.round(v / 100 * root.keyLight.max)) }
                        Caption { text: "Night light" }
                        Level { glyph: "\uf186"; unit: " K"; from: 2000; to: 6500; step: 100; fine: 50; onTyping: on => root.typing(on); value: root.kelvin; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); onSettled: v => root.night(v > 6400 ? 6500 : Math.round(v / 50) * 50) }
                        Repeater {
                            model: root.screens
                            delegate: Stack {
                                id: zoomRow
                                required property var modelData
                                function apply(percent) { zoomSet.command = ["vanta-zoom", "set", String(percent), modelData.name]; zoomSet.running = true }
                                Caption { text: "Screen zoom" + (root.screens.length > 1 ? " · " + zoomRow.modelData.name : "") }
                                Cells {
                                    Tool { implicitWidth: 26; size: 11; glyph: "\uf068"; onClicked: zoomBar.step(-5) }
                                    ZoomBar { id: zoomBar; value: zoomRow.modelData.percent; onPicked: percent => zoomRow.apply(percent) }
                                    Tool { implicitWidth: 26; size: 11; glyph: "\u002b"; onClicked: zoomBar.step(5) }
                                    // The value can also be typed.
                                    Field {
                                        id: zoomText
                                        property bool loose: true
                                        readonly property int own: 50
                                        share: 0; font.pixelSize: 12
                                        leftPadding: 4; rightPadding: 4; horizontalAlignment: TextInput.AlignHCenter
                                        readonly property string shown: zoomBar.wanted + " %"
                                        onShownChanged: if (!activeFocus) text = shown
                                        Component.onCompleted: text = shown
                                        onActiveFocusChanged: { if (activeFocus) { root.editing = true; text = String(zoomBar.wanted); selectAll() } else text = shown }
                                        onAccepted: { const v = parseInt(text); focus = false; root.typing(false); if (v) zoomRow.apply(Math.max(50, Math.min(250, v))) }
                                        Keys.onEscapePressed: { focus = false; root.typing(false) }
                                    }
                                }
                            }
                        }
                        // With a battery they are on its panel.
                        Caption { visible: root.personal && !root.hasBattery; text: "Power" }
                        Modes { visible: root.personal && !root.hasBattery }
                        Tiles { visible: root.personal; group: "power" }
                    }
                }
            }
            // A page was closed: one click brings it back.
            Line {
                id: undo
                visible: root.expanded && root.closed.length > 0; ground: "#1c1c21"
                glyph: "\uf2ea"; text: root.closed.length ? root.closed[root.closed.length - 1].title : ""; value: "undo"
                onClicked: root.undoClose()
            }
            // Where a row is dropped to put its page below.
            Rectangle {
                visible: !!root.drag && !root.drag.low && root.expanded; height: Px.at(64); color: root.overLow ? "#3a3a42" : "#1c1c21"
                Text { anchors.centerIn: parent; text: "Put it here"; color: root.overLow ? "#ffffff" : "#a5a5ae"; font.pixelSize: 13 }
            }
            // The page put at the bottom: the window itself, nothing around it. Its row in the list has its name.
            // The hole closes for a panel or for the choices when they need the room: the window stays under.
            Item {
                id: lowView
                visible: root.expanded && root.lowDocked && (root.choosing ? body.height - sheet.others - height > 240 : root.page === "" || sheet.wanted <= sheet.most - height - Px.gap * 2)
                height: root.lowTall
                // Its upper edge makes it higher or lower. It lies just above the window, which keeps all its clicks.
                Sash {
                    vertical: false; y: -height; height: 6; width: parent.width
                    property real from: 0
                    property real tall: 0
                    onPressed: mouse => { from = mapToItem(null, 0, mouse.y).y; tall = root.lowTall }
                    onPositionChanged: mouse => { if (pressed) root.lowHeight = Math.max(60, Math.min(root.lowMost, tall + from - mapToItem(null, 0, mouse.y).y)) }
                    onReleased: root.refresh()
                }
            }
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
    // Frame of a floating page: the bar on top moves it, the other edges resize it, a double click puts it back.
    readonly property var frames: focused && focused.fullscreen > 0 ? [] : windows.filter(c => Logic.hovering(c) && !/^special/.test(c.workspace.name) && (c.pinned || focused && c.workspace.id === focused.workspace.id))
    Variants {
        model: [0, 1, 2]
        PanelWindow {
            id: frame
            required property int modelData
            readonly property var win: root.frames[modelData] || null
            readonly property var box: !win ? {x: 0, y: 0, w: 1, h: 1} : root.grab && root.grab.address === win.address ? root.grab.now : {x: win.at[0], y: win.at[1], w: win.size[0], h: win.size[1]}
            readonly property bool held: !!root.grab && !!win && root.grab.address === win.address
            visible: !!win
            screen: root.screenOf
            anchors { left: true; top: true }
            readonly property int rim: 8
            margins { left: box.x - rim - screen.x; top: box.y - rim - screen.y }
            implicitWidth: box.w + rim * 2; implicitHeight: box.h + rim * 2
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            // The first pixels of the page are kept too: Chrome shows its "exit full screen" button when they are touched.
            mask: Region { width: frame.width; height: frame.height; Region { x: frame.rim; y: frame.rim + 4; width: frame.box.w; height: frame.box.h - 4; intersection: Intersection.Subtract } }
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "vanta-float"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            property bool lit: false
            Rectangle { anchors.fill: parent; color: "transparent"; border { width: frame.rim; color: frame.held || frame.lit ? "#55555e" : "#2b2b33" } }
            Rectangle { anchors.fill: parent; color: "transparent"; border { width: 1; color: frame.held || frame.lit ? "#ffffff" : "#6b6b75" } }
            component Edge: MouseArea {
                property string mode: "move"
                hoverEnabled: true; preventStealing: true
                onContainsMouseChanged: frame.lit = containsMouse
                onPressed: root.grabStart(frame.win.address, mode)
                onReleased: root.grabEnd()
                onCanceled: root.grabEnd()
            }
            // Anywhere on the contour moves it, a double click puts it back in the list.
            Edge { anchors.fill: parent; cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor; onDoubleClicked: { const i = root.all.find(i => frame.win && i.address === frame.win.address && i.shown); if (i) root.floatBack(i) } }
            Repeater {
                model: ["lt", "rt", "lb", "rb"]
                delegate: Edge {
                    required property string modelData
                    readonly property bool east: modelData.includes("r")
                    readonly property bool south: modelData.includes("b")
                    mode: modelData; width: 20; height: 20; x: east ? frame.width - width : 0; y: south ? frame.height - height : 0
                    cursorShape: east === south ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
                    Rectangle { visible: parent.containsMouse || parent.pressed; width: parent.width; height: 3; color: "#ffffff"; y: parent.south ? parent.height - 3 : 0 }
                    Rectangle { visible: parent.containsMouse || parent.pressed; width: 3; height: parent.height; color: "#ffffff"; x: parent.east ? parent.width - 3 : 0 }
                }
            }
        }
    }
    PanelWindow {
        // Where a row pulled out of the bar will float, click-through.
        id: landing
        readonly property var box: root.dragOut ? Logic.floatBox(root.room, root.dragOut) : null
        visible: !!box
        screen: root.screenOf
        anchors { left: true; right: true; top: true; bottom: true }
        exclusionMode: ExclusionMode.Ignore
        color: "transparent"
        mask: Region {}
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta-landing"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        Rectangle { visible: !!landing.box; x: landing.box ? landing.box.x - landing.screen.x : 0; y: landing.box ? landing.box.y - landing.screen.y : 0; width: landing.box ? landing.box.w : 0; height: landing.box ? landing.box.h : 0; color: "#5517171c"; border { width: 2; color: "#ffffff" } }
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

    // ---- Programs that run out of sight ---------------------------------------------------
    // Left of the battery, only those without a window. Programs of today announce themselves; the icons of old X11
    // programs, and of Windows ones, come from vanta-service.
    property var oldTray: []
    readonly property var tray: !personal ? [] : SystemTray.items.values.filter(i => i.status !== Status.Passive && !/chrom/i.test(i.id + i.title) && !windows.some(w => Logic.sameApp(w.class || "", i.id + " " + i.title))).map(i => ({key: i.id, icon: i.icon, item: i}))
        .concat(oldTray.map(o => ({key: "x" + o.id, icon: o.icon, id: o.id}))).slice(0, Math.max(2, Math.floor((panel.width - 300) / 37)))
    function trayPress(t, button, source) {
        if (t.item) {
            if (button === Qt.MiddleButton) t.item.secondaryActivate()
            else if (button === Qt.LeftButton && !t.item.onlyMenu) t.item.activate()
            else if (t.item.hasMenu) trayMenu(t.item.menu, source)
            return
        }
        // Windows programs open on a double click, one click of the bar is enough.
        const p = source.mapToItem(null, source.width / 2, 0)
        if (button === Qt.RightButton) menuDue = Date.now()
        ask("tray", {id: t.id, button: button === Qt.LeftButton ? 1 : button === Qt.RightButton ? 3 : 2, x: Math.round(screenOf.x + p.x), y: Math.round(screenOf.y + p.y), times: button === Qt.LeftButton ? 2 : 1})
    }
    // The menu of such a program, in the one of the bar.
    property var trayFrom: null
    QsMenuOpener { id: trayOpener }
    readonly property var trayActions: trayFrom && trayOpener.children ? trayOpener.children.values.filter(e => !e.isSeparator && e.enabled && e.text).map(e => [(e.checkState === Qt.Checked ? "\u2713 " : "") + e.text.replace(/_(?=[^_])/g, ""), (from => () => e.hasChildren ? trayMenu(e, from) : e.triggered())(trayFrom)]) : []
    onTrayActionsChanged: if (trayActions.length) openMenu({actions: trayActions}, trayFrom)
    function trayMenu(handle, source) { trayFrom = null; trayOpener.menu = handle; trayFrom = source }
    // A Windows program draws its own menu, as a window: it is neither a page nor a floating one, and goes beside the bar.
    property double menuDue: 0
    property var menus: ({})
    function trayMenus(list) {
        for (const a in menus) if (!list.some(w => w.address === a)) delete menus[a]
        for (const w of list) if (w.xwayland && !menus[w.address] && Date.now() - menuDue < 1500 && !windows.some(o => o.address === w.address)) {
            menus[w.address] = true; menuDue = 0
            dispatch(['hl.dsp.window.move({x=' + room.x + ',y=' + room.y + ',' + win(w.address) + '})'])
        }
        return list.filter(w => !menus[w.address])
    }
    readonly property bool usesX: windows.some(w => !!w.xwayland)
    onUsesXChanged: if (usesX) ask("x11")

    // ---- Right-click menu --------------------------------------------------------------
    function openMenu(item, source) { menuItem = item; menu.at = source.mapToItem(null, 0, 0).y; menu.visible = true }
    function menuActions(i) {
        if (!i) return []
        if (i.actions) return i.actions
        if (i.space) return [["Rename", () => renameSpace(i.space)], ["New space", () => newSpace(null)], ["Remove, keep its pages", () => removeSpace(i.space)]]
        if (i.born) return [["Close", () => close(i)]]
        if (i.low) return [].concat([["Open it large", () => lowEnd()], [i.locked ? "Unpin" : "Pin", () => setPin(i, !i.locked)]], i.locked ? [] : [["Close", () => close(i)]])
        if (i.hover) return [["Back to the list", () => floatBack(i)], ["Beside the page behind", () => floatBack(i, true)], ["Put at the bottom", () => lowPut(i)]].concat(i.locked ? [["Unpin", () => setPin(i, false)]] : [["Close", () => close(i)]])
        const side = i.view !== null ? [["Separate", () => separate(i)]] : i.active ? [] : [["Side by side", () => beside(i)]]
        side.push(["Float above", () => floatOut(i)], ["Put at the bottom", () => lowPut(i)])
        const spaced = spaces.filter(s => s.id !== homeOf[i.key]).map(s => ["Move to " + s.name, () => moveToSpace(i, s.id)]).concat([["Move to a new space", () => newSpace(i)]])
        const pin = [[i.locked ? "Unpin" : "Pin", () => setPin(i, !i.locked)]], end = i.locked ? [] : [["Close", () => close(i)]]
        if (i.kind === "window") return side.concat(spaced, pin, end)
        return side.concat(spaced, pin, [["Duplicate", () => send("duplicate_tab", {id: i.id})], [i.muted ? "Unmute" : "Mute", () => send("mute_tab", {id: i.id})]],
            i.paneActive || i.audible || i.discarded ? [] : [["Put to sleep", () => send("discard_tab", {id: i.id})]], end)
    }
    PopupWindow {
        id: menu
        property real at: 0
        visible: false
        anchor { window: panel; rect.x: panel.width; rect.y: menu.at }
        implicitWidth: 170
        implicitHeight: Math.max(1, menuColumn.implicitHeight)
        color: "#0b0b0e"
        Stack {
            id: menuColumn
            width: parent.width
            HoverHandler { id: menuOver }
            Repeater {
                model: root.menuActions(root.menuItem)
                delegate: Line { required property var modelData; height: Px.at(30); ground: "#1c1c21"; text: modelData[0]; onClicked: { menu.visible = false; modelData[1]() } }
            }
        }
    }
    // Clicking anywhere else ends typing in the bar, and the click still reaches its window.
    HyprlandFocusGrab {
        active: panel.needs && !panel.taking && !menu.visible; windows: [panel]
        onCleared: if (panel.needs && !menu.visible) root.dropPage()
    }
}
