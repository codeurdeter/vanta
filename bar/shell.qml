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
import "parts"
import "pages"
import "logic.js" as Logic

ShellRoot {
    id: root
    property bool personal: Quickshell.env("VANTA_PERSONAL_PROFILE") === "1"
    // The program that does everything that is not drawing (src/), and that started this bar.
    readonly property string tool: Quickshell.env("VANTA_BIN")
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
    // The list follows the page on the screen: its row is always in sight, and what can be done with a tab too.
    readonly property string activeRow: { const i = listed.find(i => i.active); return i ? i.key : "" }
    onActiveRowChanged: inSight.restart()
    Timer { id: inSight; interval: 50; onTriggered: { if (!root.drag) root.reveal(root.options || root.activeRow) } }
    // Rows really drawn: an empty place is only a number in memory, seen while it is on screen.
    readonly property var listed: items.filter(i => !i.low && (i.kind !== "gap" || blank && i.key === gapAt))
    // Pages floating above the others, shown apart.
    property var floats: []
    property var status: ({})
    property var screens: []
    property string page: ""
    property string pendingPower: ""
    property var workspaces: []
    property int barWidth: 240
    // From a quarter of the screen, what is wide goes side by side and gives its height to the pages.
    readonly property bool broad: expanded && !!panel.screen && panel.width >= Math.max(440, panel.screen.width / 4)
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
    property var dropMark: null
    property string overKey: ""
    property string mergeKey: ""
    // Pointer position once the row has left the bar: it will float there.
    property var dragOut: null
    // Below the list: at the bottom of the bar.
    property bool overLow: false
    // The page of the bar whose place it would take there, once there are two.
    // The row under the pointer; pages shown together light up together.
    property string overRow: ""
    readonly property var overView: { const i = overRow && !drag ? items.find(i => i.key === overRow) : null; return i ? Logic.blockOf(i) : null }
    // Among the pages of the bar: before which one it is dropped, and the line that says it.
    property int lowIndex: -1
    property var lowMark: null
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
    Process { id: pastRead; command: [root.tool, "history"]; stdout: StdioCollector { onStreamFinished: { try { root.past = JSON.parse(text) } catch(e) {} } } }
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
    function lines(text) { return text.trim().split("\n").filter(Boolean).map(l => { try { return JSON.parse(l) } catch(e) { return null } }).filter(Boolean) }
    Process { id: projectList; command: [root.tool, "files", "projects"]; stdout: StdioCollector { onStreamFinished: root.projects = root.lines(text) } }
    Process { id: fileList; property string words; command: [root.tool, "files", "find", words]; stdout: StdioCollector { onStreamFinished: if (fileList.words === root.query) root.files = root.lines(text) } onExited: if (words !== root.query && root.query.length > 1 && root.choosing) fileWait.restart() }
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
        // (without Chrome's list yet, the pairs known before a restart are kept)
        if (tabs.length || !starting) chromeMap = Logic.mapWindows(tabs, windows, chromeMap)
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
        // In the bar: after all the others, with their pages.
        next = next.filter(i => !lows[i.key]).concat(next.filter(i => lows[i.key])); order = next.map(i => i.key)
        // Pinned: an ordinary row that cannot be closed.
        for (const i of next) { i.locked = !!locked[i.key] || !!(placed[i.key] && placed[i.key].pin); i.low = lows[i.key] ? Math.max(1, Math.round(lows[i.key].height)) : 0; i.lowWide = i.low > 1 ? lows[i.key].wide || 0 : 0; i.deck = !!decks[i.key] }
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
        let mine = all.filter(i => i.kept || i.low || spaces.length < 2 || here(i))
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
        if (filled && now && !now.low && !sizing && !blank && !fillHold.running) filled = cleared = false
        if (!now || starting || spaceHold.running || now.key === lastActive) return
        const gone = lastActive !== "" && !all.some(i => i.key === lastActive)
        lastActive = now.key
        if (!walk && !now.low) seen = [now.key].concat(seen.filter(k => k !== now.key && homeOf[k] !== undefined))
        // The last page was closed and something of another space came up: stay here.
        if (now.hover) { lastFloat = now.key; return }
        if (now.low) return
        const away = spaces.length > 1 && homeOf[now.key] !== space
        if (away && gone && !blank) return Qt.callLater(goSpace, space, true)
        recent = [now.key].concat(recent.filter(k => k !== now.key && homeOf[k] !== undefined))
        if (!away) return
        space = homeOf[now.key]
    }
    // Alt+Tab: every row, the floating ones too, in the order they were last seen; those not seen yet follow. While the key is
    // held the order does not change, and only the page where it is let go counts as seen.
    property var seen: []
    property var walk: null
    function tabStep(by) {
        if (!walk) {
            const rows = items.filter(i => i.kind !== "gap" && !i.low).map(i => i.key), now = currentItem(), first = now && !now.low ? now.key : ""
            const known = seen.filter(k => rows.includes(k)), keys = [first].concat(known.concat(rows.filter(k => !known.includes(k))).filter(k => k !== first))
            walk = {keys: keys, at: 0, recent: recent}
        }
        const n = walk.keys.length
        let at = walk.at, item = null
        // One that was closed meanwhile, or the bar itself, is passed.
        for (let k = 0; k < n && !item; k++) { at = (at + by + n) % n; item = items.find(i => i.key === walk.keys[at]) || null }
        if (!item) return tabEnd()
        walk = Object.assign({}, walk, {at: at}); walkEnd.restart(); open(item)
    }
    function tabEnd() {
        const w = walk, key = w && w.keys[w.at], item = key && items.find(i => i.key === key)
        walk = null; walkEnd.stop()
        if (!item) return
        seen = [key].concat(w.keys.filter(k => k && k !== key))
        recent = (item.hover ? [] : [key]).concat(w.recent.filter(k => k !== key))
    }
    Timer { id: walkEnd; interval: 6000; onTriggered: root.tabEnd() }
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
    property var refloat: []
    property string wanted: ""
    readonly property string session: Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE")
    FileView { id: memory; path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/vanta/session.json"; blockLoading: true; atomicWrites: true; printErrors: false }
    // Written two seconds after the last real change; titles, which may move all the time, do not count.
    property string pending: ""
    Timer { id: remember; interval: 2000; onTriggered: root.keep() }
    function note() {
        if (starting || closing || !settingsLoaded) return
        for (const i of all) i.front = !!i.low && !!lowFront && i.key === lowFront.key
        const text = JSON.stringify({session: session, space: space, active: lastActive, map: chromeMap, rows: Logic.snapshot(all, homeOf, windows).concat(online ? [] : waiting)})
        if (text !== pending) { pending = text; remember.restart() }
    }
    function saved() { try { const m = JSON.parse(memory.text()); return Array.isArray(m.rows) ? m : null } catch(e) { return null } }
    function keep() { if (pending && !starting && !closing && pending !== memory.text()) memory.setText(pending) }
    Component.onCompleted: {
        const m = saved()
        if (!m || !m.rows.length) return
        space = m.space || ""; waiting = m.rows; starting = true
        // Same session: the bar alone was restarted. New session: the applications are opened again.
        if (m.session === session) { wanted = ""; startEnd.interval = 6000; chromeMap = m.map || {}; for (const r of m.rows) if (r.side === "right" || r.side === "down") setTurned(r.view, true) }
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
    // Chrome opens all its pages in one go: when none has come for a while, the missing ones will not come by themselves.
    readonly property int tabCount: tabs.length
    onTabCountChanged: if (starting && online && tabCount) calm.restart()
    Timer { id: calm; interval: 5000; onTriggered: if (root.starting && root.online && startEnd.running) { startEnd.interval = 50; startEnd.restart() } }
    Timer {
        id: startEnd
        onTriggered: {
            // Still without Chrome: keep its rows for later.
            if (!root.online && root.waiting.some(r => r.kind === "tab") && interval !== 6000) { restart(); return }
            root.pairs = Logic.joins(root.placed)
            root.refloat = Object.keys(root.placed).filter(k => root.placed[k].hover).map(k => ({key: k, box: root.placed[k].hover, kept: !!root.placed[k].kept}))
            root.relow = Object.keys(root.placed).filter(k => root.placed[k].low).map(k => ({key: k, height: root.placed[k].low, wide: root.placed[k].lowWide || 0, front: !!root.placed[k].front})).sort((a, b) => a.front - b.front)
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
            while (root.pairs.length) {
                if (root.pairs[0].holder) {
                    const h = root.pairs[0], page = root.all.find(i => i.key === h.holder)
                    // (the last page has just moved in: the list may not know it yet)
                    if (page && page.view === null && (h.tries = (h.tries || 0) + 1) < 8) return restart()
                    root.pairs = root.pairs.slice(1)
                    if (page && page.view !== null) { root.settle(page, h.side, h.ratio); return restart() }
                    continue
                }
                const p = root.pairs[0], a = root.all.find(i => i.key === p.left), b = root.all.find(i => i.key === p.right)
                root.pairs = root.pairs.slice(1)
                if (!a || !b || a.view !== null && a.view === b.view) continue
                root.join(a, b, p.side); return restart()
            }
            while (root.refloat.length) {
                const f = root.refloat[0], page = root.all.find(i => i.key === f.key)
                root.refloat = root.refloat.slice(1)
                if (page && !page.hover) { root.floatOut(page, null, f.box, f.kept); return restart() }
            }
            while (root.relow.length) { const l = root.relow[0], page = root.all.find(i => i.key === l.key); root.relow = root.relow.slice(1); if (page && !page.hover && !page.low) { root.lowPut(page, l.height, -1, l.wide); return restart() } }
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
        // In the bar: it takes the place of the page that was shown there, and the keyboard goes to it.
        if (item.low) { if (!expanded) toggle(); lowKey = item.key; lowPlace(); if (valid(item.address)) { dispatch([focusCall(item.address)]); expect(item) } return }
        filled = cleared = false; gapAt = ""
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
        // It was the window kept ready: it gets a view of its own first, unseen, like a window that has just been opened.
        if (created.workspace.name === "special:spare") {
            if (d.placed !== created.address) { d.placed = created.address; dispatch([moveCall(created.address, '"emptynm"', false), stripCall(created.address)]); wmDebounce.restart() }
            return
        }
        detaching = null
        if (tab) { const map = Object.assign({}, chromeMap); map[tab.windowId] = created.address; chromeMap = map }
        d.done(created.address)
    }
    // Pages shown together: one has a side of the screen, the others share the rest. The compositor keeps the side of its first
    // page for each view; turned: those where it is on the right or under the others.
    property var turned: ({})
    function setTurned(view, on) { if (!!turned[view] !== on) turned = Object.assign({}, turned, {[view]: on}) }
    function layoutCall(side) { return 'hl.dsp.layout("orientation' + ({up: "top", down: "bottom"}[side] || side) + '")' }
    function masterCalls(n) { return Array(Math.abs(n)).fill('hl.dsp.layout("' + (n > 0 ? "addmaster" : "removemaster") + '")') }
    function swapCall(s) { return 'hl.dsp.window.swap({window="address:' + s[0] + '",target="address:' + s[1] + '"})' }
    function shareCall(ratio) { return 'hl.dsp.layout("mfact exact ' + ratio.toFixed(4) + '")' }
    // Four pages at most are shown together, two by two: is there no room in this view for one more?
    function full(view, item) { return view !== null && all.filter(o => o.view === view && !o.hover && !o.low && (!item || o.key !== item.key)).length > 3 }
    function groupOf(i) { return i.view === null ? [i] : all.filter(o => o.view === i.view && !o.hover && !o.low) }
    // What gives a side to a page in this view, there already or just moved in: the calls, and the list in the same order.
    // ratio: share of the part on the left, or above.
    property real settling: 0
    // While a side is being given the grid is left alone; it is checked again just after, even if nothing has moved since.
    property bool fitLate: false
    function calmYet() { fitLate = Date.now() - settling < 200; return !fitLate }
    function sideCalls(view, item, address, side, ratio) {
        const s = Logic.giveSide(windows, view, address, side, turned), group = all.filter(i => i.view === view || i.key === item.key), keyOf = a => a === address ? item.key : (group.find(i => i.address === a) || all.find(i => i.address === a) || {}).key
        const keys = s.list.map(keyOf).filter(k => k), away = s.way === "right" || s.way === "down"
        order = Logic.gathered(order, keys, item.key)
        setTurned(view, away); settling = Date.now()
        return [layoutCall(s.way)].concat(masterCalls(s.masters || 0), s.swaps.map(swapCall), s.list.length > 3 || ratio === undefined ? [] : [shareCall(away ? 1 - ratio : ratio)])
    }
    // A page of a group takes this side of the screen; the others share the rest.
    function settle(item, side, ratio) {
        if (!valid(item.address) || item.view === null) return
        dispatch([focusCall(item.address)].concat(sideCalls(item.view, item, item.address, side, ratio)))
        refresh(); settled.restart()
    }
    // The same for a page that is not on the screen yet: it joins `target`.
    // (the one that comes leaves its window first: the page on the screen does not move)
    function settleBeside(target, item, side) {
        if (!target || !item || target.key === item.key || detaching || full(target.view, item)) return
        ownWindow(item, b => ownWindow(target, a => {
            const w = windows.find(c => c.address === a)
            if (!w || a === b) return
            const view = w.workspace.id, calls = sideCalls(view, item, b, side, .5)
            // The compositor puts a third page first when the first of the two has the focus, last otherwise: always last.
            const c = Logic.columnsIn(windows, view, turned), pair = c.flip ? c.right.concat(c.left) : c.left.concat(c.right)
            place(b, view)
            dispatch((pair.length === 2 ? [focusCall(pair[1].address)] : []).concat([moveCall(b, view, true), focusCall(b)], calls)); refresh(); settled.restart()
        }))
    }
    // Exchanges the current page with the one beside it: the list first, the screen follows.
    function exchange(by) {
        const now = currentItem(), w = now && now.view !== null && !now.low && !now.hover && Logic.sideways(windows, now.address, by), other = w && all.find(i => i.address === w.address && i.view === now.view)
        if (!other) return
        order = order.map(k => k === now.key ? other.key : k === other.key ? now.key : k)
        refresh(); arrange()
    }
    // The windows key and R: turns the pages shown together; a page alone gets the last one under it.
    function turnKey() {
        const now = currentItem()
        if (!now || now.low || now.hover) return
        if (now.view === null) return settleBeside(mate(now), now, "up")
        const side = Logic.sideOf(windows, now.view), w = Logic.sideHolder(windows, now.view), page = w && groupOf(now).find(i => i.address === w.address)
        if (page) { settle(page, {left: "up", up: "left", right: "down", down: "right"}[side]); if (page.key !== now.key) dispatch([focusCall(now.address)]) }
    }
    // Show `item` with `target`, after it: on the right, or under it when `side` is "up". A group keeps its way.
    // The rest of their Chrome windows stays where it was.
    function join(target, item, side) {
        if (!target || !item || target.key === item.key || detaching || full(target.view, item)) return
        ownWindow(item, b => ownWindow(target, a => {
            const w = windows.find(c => c.address === a)
            if (!w || a === b) return
            // The last of its group: nothing that is already on the screen changes its place in the list.
            const group = all.filter(i => target.view !== null && i.view === target.view).map(i => i.key), last = Math.max.apply(null, [target.key].concat(group).map(k => order.indexOf(k)))
            order = Logic.moved(order, item.key, last + 1)
            place(b, w.workspace.id)
            const many = group.filter(k => k !== item.key).length
            dispatch([moveCall(b, w.workspace.id, true)].concat(many < 2 ? [layoutCall(side || "left")] : []))
            if (many < 2) setTurned(w.workspace.id, false)
            settled.restart()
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
    function currentItem() { return items.find(i => i.active) || all.find(i => i.low && i.active) }
    // The last page seen on the main part of the screen, other than this one.
    function lastItem(except) { const k = recent.find(k => k !== except && pages.some(i => i.key === k)); return pages.find(i => i.key === k) }
    // The page on screen, or the one behind a floating page.
    function backItem() { const now = currentItem(); return now && !now.hover && !now.low ? now : items.find(i => i.shown && !i.low && !i.hover) || lastItem() }
    function splitToggle() {
        const now = currentItem()
        if (!now) return
        if (now.low) return
        // A floating page settles beside the page behind it.
        if (now.hover) return floatBack(now, true)
        if (now.view !== null) return items.filter(i => i.view === now.view && i.key !== now.key).forEach(separate)
        join(now, mate(now))
    }
    // The page seen before this one. With everything in one Chrome window, the next page of the list.
    function mate(now) {
        const last = windows.filter(w => w.address !== now.address && !w.floating && !full(w.workspace.id)).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0]
        return last && items.find(i => i.address === last.address && (i.kind === "window" || i.paneActive)) || Logic.neighbour(pages, now.key, 1)
    }
    function newPane() {
        const now = backItem()
        if (!now || full(now.view)) return send("new_pane")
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
        const c = Logic.columns(windows, turned), panes = c.left.concat(c.right), text = [c.view, c.left.length, c.right.length, !!c.turn, !!turned[c.view]].join()
        if (detaching || starting || !calmYet()) return
        // Two left, or one: they are told from the first one again, in the order of the list.
        if (turned[c.view] && panes.length < 3) {
            const share = panes.length < 2 ? 0 : c.stacked ? panes[0].size[1] / (panes[0].size[1] + panes[1].size[1]) : panes[0].size[0] / (panes[0].size[0] + panes[1].size[0])
            setTurned(c.view, false); settling = Date.now()
            dispatch([layoutCall(c.stacked ? "up" : "left")].concat(share && (all.find(i => i.view === c.view) || {}).address !== panes[1].address ? [swapCall([panes[1].address, panes[0].address])] : [], share ? [shareCall(share)] : []))
            return settled.restart()
        }
        if (!c.change || text === gridTried) return
        gridTried = text; gridAgain.restart()
        if (c.turn) { setTurned(c.view, false); dispatch([layoutCall("left")]); return settled.restart() }
        dispatch(masterCalls(c.change))
        wmDebounce.restart()
    }
    Timer { id: gridAgain; interval: 1500; onTriggered: root.gridTried = "" }
    // The screen follows the list: its pages from left to right, then from top to bottom.
    function arrange() {
        const c = Logic.columns(windows, turned)
        if (c.change || detaching || starting || held.length || !calmYet()) return
        const swaps = Logic.exchanges(windows, all.filter(i => i.view === c.view && i.address).map(i => i.address), turned), text = c.view + JSON.stringify(swaps)
        if (!swaps.length || text === gridTried) return
        gridTried = text; gridAgain.restart()
        dispatch(swaps.map(swapCall))
        wmDebounce.restart()
    }
    // Where every row is, in the list and among those of the pages shown in the bar.
    function unfolds(i) { return optionsTall(i) + deckTall(i) }
    // From 440 on, what a row unfolds takes fewer lines.
    function flatRow(i) { return (broad && (i.low ? glued : listed).length > 1 ? Px.at(lowWide / 2) : lowWide) >= 440 }
    readonly property var listLay: Logic.lines(listed, broad, list.width, rowHeight, Px.gap, Px.at, unfolds, () => 0)
    readonly property var glueLay: glueWith(unfolds, lowFront ? lowTall(lowFront) : 0)
    function glueWith(extra, tall) { return Logic.stack(glued, broad, glue.width, rowHeight, Px.gap, Px.at, extra, tall, Px.at(5)) }
    readonly property var nowhere: ({x: 0, y: 0, w: 0, second: false, cut: false, down: false, extra: 0, fill: 0, page: 0, tall: 0})
    function rowAt(x, y) { return Logic.under(listLay, listed, list.width, rowHeight, x, y + list.contentY) }
    function scrollTo(y) { list.contentY = Px.at(Math.max(0, Math.min(list.contentHeight - list.height, y))) }
    function reveal(key) {
        const r = listLay.rows[key]
        if (!r) return
        const end = r.y + rowHeight + r.extra
        if (end > list.contentY + list.height) scrollTo(end - list.height)
        if (r.y < list.contentY) scrollTo(r.y)
    }

    // ---- Floating pages ------------------------------------------------------------------
    // One comes in front, and leaves (without closing) as soon as something behind it is chosen.
    // Kept in front, it stays over every page. Put away, it waits in a hidden view.
    property string lastFloat: ""
    readonly property var room: { const s = screenOf; return {x: s.x + panel.narrow, y: s.y, w: s.width - panel.narrow, h: s.height} }
    // Around a floating page: its frame, with a head. The page and its frame always stay on the screen: beside the bar by
    // themselves, over it when they are put there.
    readonly property int rimWide: 8
    readonly property int headTall: 28
    function framed(r) { return {x: r.x + rimWide, y: r.y + headTall, w: r.w - rimWide * 2, h: r.h - headTall - rimWide} }
    readonly property var beside: framed(room)
    readonly property var whole: framed({x: screenOf.x, y: screenOf.y, w: screenOf.width, h: screenOf.height})
    // {address: the view it is over}
    property var overBar: ({})
    function overCalls(address, on) { return on ? ['hl.dsp.window.tag({tag="+over",' + win(address) + '})', 'hl.dsp.window.pin({action="enable",' + win(address) + '})', 'hl.dsp.window.alter_zorder({mode="top",' + win(address) + '})'] : ['hl.dsp.window.pin({action="disable",' + win(address) + '})', 'hl.dsp.window.tag({tag="-over",' + win(address) + '})'] }
    function setOver(address, view) { const o = Object.assign({}, overBar); if (view) o[address] = view; else delete o[address]; overBar = o }
    // The bar goes under the pages that float over it, except while it is being used.
    readonly property bool covered: page === "" && !editing && !drag && !sizing && frames.some(w => (grab && grab.address === w.address ? grab.now.x : w.at[0]) - rimWide < screenOf.x + panel.width)
    function win(address) { return 'window="address:' + address + '"' }
    Timer { id: floatHold; interval: 600; onTriggered: root.settleFloats() }
    function change(address, values) { windowsText = ""; windows = windows.map(w => w.address === address ? Object.assign({}, w, values) : w) }
    // box and kept: as remembered from the last session, then it starts put away.
    function floatOut(item, at, box, kept) {
        if (item && item.low) return lowEnd(item, at ? () => floatOut(all.find(i => i.key === item.key), at) : null)
        if (!item || item.hover || detaching) return
        // What will be behind: the page on screen, or the previous one when that page itself comes out.
        const now = backItem(), rest = item.view !== null ? items.find(i => i.view === item.view && i.key !== item.key) : null
        const behind = now && now.key !== item.key ? now : rest || lastItem(item.key) || pages.find(i => i.key !== item.key)
        ownWindow(item, a => {
            const b = Logic.floatBox(box ? whole : beside, at, box), back = behind && all.find(i => i.key === behind.key), w = back && windows.find(c => c.address === back.address)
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
            const b = Logic.keepInside(beside, w.at[0], w.at[1], w.size[0], w.size[1]), x = b.x, y = b.y
            calls.push('hl.dsp.window.tag({tag="+hover",' + win(w.address) + '})', 'hl.dsp.window.tag({tag="+born",' + win(w.address) + '})')
            if (b.w !== w.size[0] || b.h !== w.size[1]) calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(w.address) + '})')
            if (x !== w.at[0] || y !== w.at[1]) calls.push('hl.dsp.window.move({x=' + x + ',y=' + y + ',' + win(w.address) + '})')
            lastFloat = "w" + w.address
            w.tags = (w.tags || []).concat(["hover", "born"])
        }
        if (calls.length) { floatHold.restart(); dispatch(calls); refresh() }
        if (!strays.running && Logic.popups(popups, windows, chromeMap).length) strays.restart()
    }
    // Never outside of the screen, nor by themselves over the bar: some programs (Windows ones above all) place themselves again after they have opened, and
    // the bar may get wider. A program that insists is left alone after a few times.
    property var pushed: ({})
    function pushOut() {
        if (grab || sizing) return
        const mid = screenOf.x + screenOf.width / 2, calls = [], now = Date.now()
        for (const w of windows) {
            // (the bar was restarted)
            if (Logic.over(w) && !overBar[w.address] && w.workspace.id > 0) setOver(w.address, w.workspace.id)
            const b = Logic.hovering(w) && w.mapped !== false && !w.fullscreen ? Logic.aside(beside, mid, w.at, w.size, overBar[w.address] ? whole : null) : null
            if (!b) continue
            const p = pushed[w.address] && now - pushed[w.address].since < 4000 ? pushed[w.address] : pushed[w.address] = {since: now, count: 0}
            if (++p.count > 8) continue
            if (b.w !== w.size[0] || b.h !== w.size[1]) calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(w.address) + '})')
            calls.push('hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(w.address) + '})')
        }
        if (calls.length) { dispatch(calls); pushAgain.restart() }
    }
    // The compositor does not tell when a window moves or changes its size by itself: looked at again after a click, and
    // slowly while an old kind of window, the only ones that do it, floats on the screen or lies in the bar.
    Timer { id: pushAgain; interval: 250; onTriggered: root.readWindows() }
    Timer { interval: 800; repeat: true; running: root.windows.some(w => w.xwayland && (Logic.hovering(w) || Logic.docked(w)) && !/^special/.test(w.workspace.name)); onTriggered: root.readWindows() }
    onRoomChanged: pushSoon.restart()
    Timer { id: pushSoon; interval: 60; onTriggered: root.pushOut() }
    // The page may still change the name of its window: once it is quiet.
    Timer {
        id: strays; interval: 80
        onTriggered: { for (const w of root.online ? Logic.popups(root.popups, root.windows, root.chromeMap) : []) {
            const b = Logic.floatBox(root.beside, null, [root.room.x + (root.room.w - 540) / 2, root.room.y + (root.room.h - 680) / 2, 540, 680])
            const under = root.windows.filter(c => !c.floating && !/^special/.test(c.workspace.name) && c.address !== w.address && c.focusHistoryID >= 0).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0], a = w.address
            root.welcomed[a] = true; floatHold.restart(); root.lastFloat = "w" + a
            root.dispatch(['hl.dsp.window.tag({tag="+hover",' + root.win(a) + '})', 'hl.dsp.window.tag({tag="+born",' + root.win(a) + '})', 'hl.dsp.window.fullscreen_state({internal=0,client=0,action="set",' + root.win(a) + '})', 'hl.dsp.window.float({action="enable",' + root.win(a) + '})',
                'hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + root.win(a) + '})', 'hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + root.win(a) + '})'].concat(under ? [root.moveCall(a, under.workspace.id, true)] : [], [root.focusCall(a)]))
            root.change(a, {tags: ["hover", "born"], floating: true, at: [b.x, b.y], size: [b.w, b.h], workspace: under ? under.workspace : w.workspace}); root.refresh()
        } }
    }
    // Back in the list as a page of its own, or beside the page behind it.
    function floatBack(item, beside, side) {
        if (!valid(item.address)) return
        const page = beside ? backItem() : null, back = page && !full(page.view, item) ? page : null, w = back && windows.find(c => c.address === back.address)
        const calls = w && side ? sideCalls(w.workspace.id, item, item.address, side, .5) : []
        floatHold.restart()
        dispatch(['hl.dsp.window.pin({action="disable",' + win(item.address) + '})', moveCall(item.address, w ? w.workspace.id : '"emptynm"', true), 'hl.dsp.window.float({action="disable",' + win(item.address) + '})', 'hl.dsp.window.tag({tag="-hover",' + win(item.address) + '})', 'hl.dsp.window.tag({tag="-over",' + win(item.address) + '})', focusCall(item.address)].concat(calls))
        setOver(item.address, 0)
        change(item.address, {tags: [], floating: false, pinned: false})
    }
    function showFloat(item) {
        if (!valid(item.address)) return
        page = ""; endEdit()
        const back = blank ? null : backItem()
        // Without a known row, over whatever was last on screen.
        const w = back && windows.find(c => c.address === back.address) || (blank ? null : windows.filter(c => !c.floating && c.focusHistoryID >= 0).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0])
        floatHold.restart(); lastFloat = item.key
        dispatch((item.kept ? [] : [moveCall(item.address, w ? w.workspace.id : '"emptynm"', true)]).concat([focusCall(item.address), 'hl.dsp.window.bring_to_top()'], overBar[item.address] ? overCalls(item.address, true) : []))
        if (overBar[item.address] && w) setOver(item.address, w.workspace.id)
        if (item.kind === "tab" && !item.paneActive) send("activate_tab", {id: item.id, quick: true})
        // The one that was in front makes room.
        for (const f of floats) if (f.shown && !f.kept && f.address !== item.address) hideFloat(f)
    }
    function hideFloat(item) {
        if (!valid(item.address)) return
        putAway(item.address)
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
        if (!w || floatHold.running || grab) return
        // Reached without the bar (the keys, a program that calls): it was put away, it comes in front as from the list.
        if (w.workspace.name === "special:hover") { const i = floats.find(i => i.address === w.address); if (i) showFloat(i); return }
        if (w.floating) return
        for (const c of windows) if (Logic.hovering(c) && !Logic.fixed(c) && (overBar[c.address] || c.workspace.id) !== w.workspace.id && !/^special/.test(c.workspace.name)) putAway(c.address)
    }
    function putAway(address) { const w = windows.find(c => c.address === address); dispatch((w && w.pinned ? ['hl.dsp.window.pin({action="disable",' + win(address) + '})'] : []).concat([moveCall(address, '"special:hover"', false)])) }
    function clicked() {
        if (menu.visible && !menuOver.hovered) menu.visible = false
        if (windows.some(c => Logic.hovering(c) && !/^special/.test(c.workspace.name))) pushAgain.restart()
        const front = windows.filter(c => Logic.hovering(c) && !Logic.fixed(c) && !/^special/.test(c.workspace.name))
        if (front.length && !grab) pointer((x, y) => {
            if (x < room.x || windows.some(c => c.floating && !/^special/.test(c.workspace.name) && Logic.within(c, x, y, 10, headTall + 2))) return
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
        const b = g.mode === "move" ? Logic.keepInside(whole, g.x + dx, g.y + dy, g.w, g.h) : Logic.stretched(whole, g, g.mode, dx, dy)
        if (b.x === g.now.x && b.y === g.now.y && b.w === g.now.w && b.h === g.now.h) return
        const w = windows.find(c => c.address === g.address), over = b.x < beside.x
        if (w && !Logic.fixed(w) && over !== !!overBar[g.address]) { setOver(g.address, over ? w.workspace.id : 0); dispatch(overCalls(g.address, over)); change(g.address, {pinned: over, tags: (w.tags || []).filter(t => !Logic.over({tags: [t]})).concat(over ? ["over"] : [])}) }
        dispatch((b.w !== g.now.w || b.h !== g.now.h ? ['hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + win(g.address) + '})'] : []).concat(['hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(g.address) + '})']))
        grab = Object.assign({}, g, {now: b})
    }
    function grabEnd() { const g = grab; grab = null; if (g) { change(g.address, {at: [g.now.x, g.now.y], size: [g.now.w, g.now.h]}); refresh(); settled.restart() } }
    Timer { interval: 8; repeat: true; running: !!root.grab; onTriggered: if (!root.grabAsked) { root.grabAsked = true; root.pointer((x, y) => { root.grabAsked = false; if (root.grab) root.grabStep(x, y) }) } }

    // ---- Pages shown in the bar --------------------------------------------------------
    // A stack of rows like the list, and one page at a time under them; the others wait out of sight and go on playing.
    // Any page or window, and the real one: it is laid under a hole of the bar, below the titles, and stays on the screen
    // whatever is open beside the bar. The bar only decides where the holes are; what is inside belongs to the window.
    // {key: {height, shape, fill}}. height: as pulled by hand, or 0. shape: height for a width of 1, of what keeps its own
    // (a game, a player). fill: a video or a game on the full screen of its page, width for a height of 1, or 0: the
    // width of the bar gives the height, nothing black is left.
    property var lows: ({})
    function lowSet(key, values) { if (lows[key]) lows = Object.assign({}, lows, {[key]: Object.assign({}, lows[key], values)}) }
    function lowDrop(key) { const l = Object.assign({}, lows); delete l[key]; lows = l }
    function winOf(i) { return windows.find(w => w.address === i.address) || null }
    readonly property real lowWide: panel.width - Px.gap
    // Heights set by hand stay as long as the bar keeps its width. With another width a video or a game takes its shape
    // again; an ordinary page keeps its height when there is room.
    property bool lowPulled: false
    function lowHand(l) { return l.height > 1 && l.wide === lowWide }
    function lowHeights(values) {
        const l = Object.assign({}, lows)
        for (const k in values) if (l[k]) l[k] = Object.assign({}, l[k], {height: values[k], wide: lowWide})
        lows = l
    }
    // The room is shared by Logic.heights: nothing is ever drawn over something else.
    // Each one as if it were the one shown: it waits at the size it will have, and nothing moves in it when it comes.
    readonly property var lowPlan: {
        const h = {}, room = body.height - sheet.others - titlesTall
        for (const i of glued) {
            const p = {key: i.key, want: lowOwn(i), least: lowLeast(i), kind: !lows[i.key] ? "" : lowHand(lows[i.key]) ? "hand" : lowFirm(i) ? "firm" : "loose"}
            if (p.want > 0) Object.assign(h, Logic.heights([p], room, listLay.count, rowHeight, broad))
        }
        return h
    }
    // The page that is shown: the last one asked for; once it is gone, the one that took its place among the rows. After the
    // bar alone was restarted, the one that is on the screen.
    property string lowKey: ""
    onLowKeyChanged: Qt.callLater(note)
    property var lowLast: ({spot: 0})
    readonly property var lowFront: glued.find(i => i.key === lowKey) || lowKey === "" && glued.find(i => (winOf(i) || {}).pinned) || glued[Math.max(0, Math.min(lowLast.spot, glued.length - 1))] || null
    onLowFrontChanged: { if (lowFront) { lowLast.spot = glued.indexOf(lowFront); if (lowKey !== lowFront.key) Qt.callLater(lowKeep) } lowSoon.start() }
    function lowKeep() { if (lowFront) lowKey = lowFront.key }
    // Ordinary pages share the height set by hand, so that the rows do not move from one to the other. What has a shape of its own keeps it.
    function lowShaped(i) { return !!lows[i.key] && lows[i.key].fill > 0 || !Logic.bends(winOf(i)) }
    function lowSize(height) { const values = {}; for (const i of lowShaped(lowFront) ? [lowFront] : glued.filter(i => !lowShaped(i))) values[i.key] = height; lowHeights(values) }
    function lowWant(i) { return Px.at(lowPlan[i.key] || 0) }
    function lowFirm(i) { const l = lows[i.key]; return lowHand(l) || l.fill > 0 || !Logic.bends(winOf(i)) }
    function lowOwn(i) {
        const l = i.low ? lows[i.key] : null
        if (!l || !expanded || !Logic.docked(winOf(i))) return 0
        const least = (lowFloor[i.address] || {h: 0}).h
        return Math.max(least, lowHand(l) ? l.height : l.fill > 0 ? lowWide / l.fill : !Logic.bends(winOf(i)) ? lowWide * l.shape : l.height > 1 ? l.height : Math.min(body.height * .6, lowWide * l.shape))
    }
    // Their rows are at the bottom of the bar, each with its page: one does not go without the other. The pages close
    // for a panel or for the choices when these need the room; the titles stay.
    readonly property var glued: items.filter(i => i.low)
    readonly property real titlesTall: glued.length ? glueWith(deckTall, 0).height : 0
    readonly property real gluedTall: glued.length ? glueWith(unfolds, 0).height + lowWant(lowFront) : 0
    readonly property bool glueRoom: choosing ? body.height - sheet.others - gluedTall > 240 : page === "" || sheet.wanted <= sheet.space - gluedTall - Px.gap * 2
    function lowTall(i) { return glueRoom ? lowWant(i) : 0 }
    // Where each page is, in the bar: y and h all of it, from and to what the list lets see of it, edge where it is pulled.
    readonly property real glueTop: body.y + bottom.y + glue.y
    readonly property var spots: {
        if (!glue.visible || !lowFront || !glueLay.tall) return []
        const top = glueTop, y = top - glue.contentY, at = y + glueLay.page - Px.gap
        return [{key: lowFront.key, address: lowFront.address, edge: y, y: at, h: glueLay.tall, from: Math.max(at, top), to: Math.min(at + glueLay.tall, top + glue.height)}]
    }
    readonly property var holes: spots.filter(s => s.to - s.from >= 1)
    // What the bar paints behind everything: all of it but the holes.
    readonly property var walls: { const out = []; let y = 0; for (const h of holes) { out.push({y: y, h: h.from - y}); y = h.to } out.push({y: y, h: panel.height - y}); return out }
    onSpotsChanged: lowSoon.start()
    // The same place for one that waits: all of them end at the bottom of the bar.
    function lowWait(i) { const s = spots[0], h = lowWant(i); return s && h > 0 && !(winOf(i) || {}).xwayland ? {y: s.y + s.h - h, h: h} : null }
    onExpandedChanged: lowSoon.start()
    Timer { id: lowSoon; interval: 16; onTriggered: root.lowPlace() }
    // Where the window goes: a little larger than the hole when the zoom gives fractions, never smaller.
    function lowBox(s) { return {x: screenOf.x, y: screenOf.y + Math.floor(s.y), w: Math.ceil(lowWide), h: Math.ceil(s.y + s.h) - Math.floor(s.y)} }
    // Chrome refuses to be narrower than 500, except for its small windows without tabs: the page moves into one, as
    // it is, and back into an ordinary window when it returns to the list. These are the ones we made.
    property var lowTabs: ({})
    function lowMine(t) {
        if (!lowTabs[t.id] && (windows.some(w => Logic.small(w) && w.title === t.title) || waiting.some(r => r.low && r.kind === "tab" && r.url === t.url))) lowTabs[t.id] = true
        return !!lowTabs[t.id]
    }
    // The last box asked for each window.
    property var lowPlaced: ({})
    onFocusedChanged: lowSoon.start()
    // A Chrome window without tabs has nothing to hide: told that it is full screen, it would only show its warning and its round cross.
    function dock(address) {
        const a = win(address), w = windows.find(c => c.address === address)
        delete lowPlaced[address]
        dispatch(['hl.dsp.window.tag({tag="+low",' + a + '})', 'hl.dsp.window.float({action="enable",' + a + '})'].concat(w && Logic.isChrome(w) && !Logic.small(w) ? ['hl.dsp.window.fullscreen_state({internal=0,client=2,action="set",' + a + '})'] : []))
        change(address, {tags: ["low"], floating: true, pinned: false})
    }
    function lowPlace() {
        // A folded bar has no room for them, a full screen page no place: they wait out of sight, and go on playing.
        const hide = !expanded || windows.some(c => c.fullscreen > 1 && !Logic.docked(c) && focused && c.workspace.id === focused.workspace.id)
        const calls = [], gone = [], after = []
        for (const i of all) {
            const w = i.low ? winOf(i) : null
            if (!w || !Logic.docked(w)) continue
            const a = win(w.address), away = /^special/.test(w.workspace.name), s = spots.find(s => s.key === i.key)
            if (hide) {
                if (!away) { calls.push('hl.dsp.window.pin({action="disable",' + a + '})', moveCall(w.address, '"special:low"', false)); after.push([w.address, {pinned: false, workspace: {id: -97, name: "special:low"}}]) }
                continue
            }
            const front = !!lowFront && i.key === lowFront.key, place = front ? s : sizing || lowPulled ? null : lowWait(i), b = place ? lowBox(place) : null, text = b ? [b.x, b.y, b.w, b.h].join() : ""
            // (an old program follows the edge of the bar once it is let go: each new size makes it jump)
            if (b && text !== lowPlaced[w.address] && !(w.xwayland && (sizing || lowPulled))) {
                if (w.xwayland) { lowAsked[w.address] = Date.now(); delete lowBack[w.address]; lowWatch.left = 30; lowWatch.restart() }
                calls.push('hl.dsp.window.resize({x=' + b.w + ',y=' + b.h + ',' + a + '})', 'hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + a + '})'); lowPlaced[w.address] = text }
            // The one that comes is on the screen before the other one leaves.
            if (!front) { if (!away) { gone.push('hl.dsp.window.pin({action="disable",' + a + '})', moveCall(w.address, '"special:low"', false)); after.push([w.address, {pinned: false, workspace: {id: -97, name: "special:low"}}]) } continue }
            if (away || !w.pinned) { calls.push(moveCall(w.address, '"+0"', false), 'hl.dsp.window.pin({action="enable",' + a + '})'); after.push([w.address, {pinned: true, workspace: away && focused ? focused.workspace : w.workspace}]) }
        }
        if (calls.length || gone.length) dispatch(calls.concat(gone))
        for (const c of after) change(c[0], c[1])
    }
    // An old kind of window (X11, every Windows game) may answer a new size by moving itself, often to the middle of the
    // screen, and nothing tells it: looked at for a moment after each size, then slowly, and put back.
    property var lowBack: ({})
    onSizingChanged: lowSoon.start()
    onLowPulledChanged: lowSoon.start()
    Timer { id: lowWatch; property int left: 0; interval: 25; repeat: true; onTriggered: { root.readWindows(); if (--left <= 0) stop() } }
    function lowThere(w, b) { return Math.abs(w.at[0] - b.x) < 2 && Math.abs(w.at[1] - b.y) < 2 }
    function lowBigger(w, b) { return w.size[0] > b.w + 1 || w.size[1] > b.h + 1 }
    // Some do not go under a size of their own, and take it back a moment later: they lead. It is learnt from what they do, for
    // as long as they are in the bar: their page, and the bar itself, are never smaller.
    property var lowFloor: ({})
    property var lowAsked: ({})
    readonly property real lowNeed: lowFront ? (lowFloor[lowFront.address] || {w: 0}).w : 0
    function lowLeast(i) { return Math.max(60, i && lowFloor[i.address] ? lowFloor[i.address].h : 0) }
    function lowLearn(w, b) {
        const was = lowFloor[w.address] || {w: 0, h: 0}, by = Math.max(0, w.size[1] - b.h)
        lowFloor = Object.assign({}, lowFloor, {[w.address]: {w: w.size[0] > b.w + 1 ? w.size[0] + Px.gap : was.w, h: by > 1 ? w.size[1] : was.h}})
    }
    function lowSettle() {
        const calls = []
        for (const s of spots) {
            const w = windows.find(w => w.address === s.address), b = lowBox(s)
            if (!w || !w.xwayland || !w.pinned || sizing || lowPulled || lowPlaced[w.address] !== [b.x, b.y, b.w, b.h].join()) continue
            if (lowBigger(w, b) && Date.now() - (lowAsked[w.address] || 0) > 700) { lowLearn(w, b); continue }
            if (lowThere(w, b)) continue
            // One that insists is left alone after a while.
            const t = lowBack[w.address] || {n: 0, at: 0}, now = Date.now(), n = now - t.at > 5000 ? 1 : t.n + 1
            lowBack[w.address] = {n: n, at: now}
            if (n <= 10) calls.push('hl.dsp.window.move({x=' + b.x + ',y=' + b.y + ',' + win(w.address) + '})')
        }
        if (calls.length) { dispatch(calls); lowWatch.left = Math.max(lowWatch.left, 12); lowWatch.start() }
    }
    property var askedShape: ({})
    function lowLook() {
        for (const key of Object.keys(lows)) {
            const i = all.find(i => i.key === key), t = i && i.kind === "tab" ? tabs.find(t => t.id === i.id) : null
            if (!t) continue
            const fill = !t.fill ? 0 : t.fill.loose ? lows[key].fill : Math.max(.2, Math.min(5, t.fill.shape))
            // (a video put in full screen, or another shape: its own height comes back)
            if (fill !== lows[key].fill) lowSet(key, {fill: fill, height: fill > 0 ? 0 : lows[key].height})
            if (online && askedShape[t.id] !== t.windowId) { askedShape[t.id] = t.windowId; send("shape", {id: t.id}) }
        }
    }
    // A game or a player of the system does not say its shape: it is read on the screen, from the black it leaves around
    // its picture. (Without any black it says nothing: some fill whatever they are given.) Looked at once it is in place, and when it shows something else.
    property var lowRead: ({})
    readonly property var lowUnread: {
        for (const s of holes) {
            const w = windows.find(w => w.address === s.address)
            if (w && !Logic.bends(w) && w.pinned && lowThere(w, lowBox(s)) && Math.abs(w.size[0] - lowBox(s).w) < 2 && s.from === s.y && s.to === s.y + s.h && lowRead[w.address] !== w.title) return {key: s.key, address: w.address, title: w.title, box: lowBox(s)}
        }
        return null
    }
    Timer { interval: 900; running: !!root.lowUnread && !root.sizing && !lowFrame.running; onTriggered: { const u = root.lowUnread, b = u.box; lowFrame.asked = u; lowFrame.command = [root.tool, "frame", b.x + "," + b.y + " " + b.w + "x" + b.h]; lowFrame.running = true } }
    Process {
        id: lowFrame
        property var asked: null
        stdout: StdioCollector { onStreamFinished: { const u = lowFrame.asked, s = Number(text), own = u.box.w / u.box.h; root.lowRead = Object.assign({}, root.lowRead, {[u.address]: u.title}); if (s > .1 && Math.abs(s - own) > own * .02) root.lowSet(u.key, {shape: 1 / s}) } }
    }
    // At the end of the stack, or before the one at `at`; -1: where the order of the rows has it. It is the one shown.
    // height and wide: as it was set by hand, and the width of the bar then.
    function lowPut(item, height, at, wide) {
        if (!item || item.kind === "gap" || item.born || item.low || detaching) return
        page = ""; endEdit()
        const now = backItem(), next = at >= 0 && glued[at] ? glued[at].key : "", keep = at === -1
        const behind = now && now.key !== item.key ? now : lastItem(item.key) || pages.find(i => i.key !== item.key)
        const seen = item.shown, was = winOf(item)
        const shape = was && !Logic.bends(was) ? !was.floating ? .5625 : Math.max(.2, Math.min(2, was.size[1] / Math.max(1, was.size[0]))) : .75
        if (item.kind === "tab") lowTabs[item.id] = true
        ownWindow(item, a => {
            const fresh = a !== item.address, others = glued.filter(i => i.key !== item.key), last = others[others.length - 1]
            if (!keep && last) { order = order.filter(k => k !== item.key); order.splice(next && order.includes(next) ? order.indexOf(next) : order.indexOf(last.key) + 1, 0, item.key) }
            const like = !(height > 1) && Logic.bends(was) && others.find(i => !lowShaped(i) && lowHand(lows[i.key]))
            const tall = height > 1 ? height : like ? lows[like.key].height : 0
            lowKey = item.key
            lows = Object.assign({}, lows, {[item.key]: {height: tall, wide: tall ? height > 1 && wide || lowWide : 0, shape: shape, fill: 0}})
            lowHold.restart()
            if (item.hover) dispatch(['hl.dsp.window.pin({action="disable",' + win(a) + '})', 'hl.dsp.window.tag({tag="-hover",' + win(a) + '})'])
            if (!Logic.docked(windows.find(w => w.address === a))) dock(a)
            refresh(); lowPlace(); lowLook()
            const back = behind && all.find(i => i.key === behind.key)
            if (back && (seen || fresh)) open(back)
            else if (seen || fresh) { blank = true; dispatch(['hl.dsp.focus({workspace="emptynm"})']); refresh() }
        }, true)
    }
    // Back on the main part of the screen, an ordinary row again.
    function lowEnd(i, then) {
        const w = winOf(i), tab = i.kind === "tab" ? tabs.find(t => t.id === i.id) : null
        lowDrop(i.key); lowHold.restart()
        if (lowFloor[i.address]) { const f = Object.assign({}, lowFloor); delete f[i.address]; lowFloor = f }
        const done = () => { refresh(); if (then) then(); else { const row = all.find(o => o.key === i.key); if (row) open(row) } }
        if (!w || !Logic.docked(w)) return done()
        delete lowPlaced[w.address]
        if (tab && tab.popup && online) {
            awaitWindow(tab.id, tab.windowId, done)
            return send("split_tab", {id: tab.id})
        }
        const a = win(w.address)
        dispatch(['hl.dsp.window.pin({action="disable",' + a + '})', moveCall(w.address, '"emptynm"', true), 'hl.dsp.window.float({action="disable",' + a + '})', 'hl.dsp.window.tag({tag="-low",' + a + '})'])
        change(w.address, {tags: [], floating: false, pinned: false, workspace: {id: -1000 - parseInt(w.address.slice(-6), 16), name: ""}})
        done()
    }
    function lowToggle() { const now = currentItem(), first = lowFront; now && now.low ? lowEnd(now) : now ? lowPut(now) : first && open(first) }
    // While one is being put down, the windows are still those from before.
    Timer { id: lowHold; interval: 600; onTriggered: root.refresh() }
    function lowFollow() {
        if (starting || detaching || lowHold.running) return
        // Still laid in the bar by the compositor (the bar was restarted, or the page was not recognised at once): shown again.
        const back = all.filter(i => !i.low && !i.hover && i.kind !== "gap" && Logic.docked(winOf(i)))
        if (back.length) { const l = Object.assign({}, lows); for (const i of back) { const p = relow.find(r => r.key === i.key) || {}, tall = p.height > 1 ? p.height : 0; l[i.key] = {height: tall, wide: tall ? p.wide || lowWide : 0, shape: Logic.bends(winOf(i)) ? .75 : .5625, fill: 0} } lows = l; return Qt.callLater(refresh) }
        for (const key of Object.keys(lows)) {
            const i = all.find(i => i.key === key)
            if (!i) { if (online || key[0] === "w") lowDrop(key); continue }
            if (!valid(i.address)) continue
            // Another page was opened in its window.
            if (i.kind === "tab" && !i.paneActive) return lowEnd(i)
            if (!Logic.docked(winOf(i))) dock(i.address)
        }
        // One that waited got the keyboard without the bar (a program that calls): it is the one to show.
        const called = expanded && focused && focused.workspace.name === "special:low" ? glued.find(i => i.address === focused.address) : null
        if (called) { lowKey = called.key; dispatch(['hl.dsp.workspace.toggle_special("low")']) }
        lowPlace(); lowLook()
        if (called) dispatch([focusCall(called.address)])
    }
    property var relow: []

    // ---- Dragging rows -----------------------------------------------------------------
    function orderAt(index) { const at = listed[index], end = listed[listed.length - 1]; return at ? order.indexOf(at.key) : end ? order.indexOf(end.key) + 1 : order.length }
    property real dragX: 0
    // Dropped here, it leaves its group: the pointer is on none of the pages of the group.
    property bool dropOut: false
    function dragMove(y, over_, x) {
        if (x !== undefined) dragX = x
        dragY = y; overSpace = over_ || ""
        overLow = !dragOut && !overSpace && y > list.height
        if (overLow) {
            const at = Logic.under(glueLay, glued, glue.width, rowHeight, dragX, y - bottom.y - glue.y + glue.contentY), r = at && glueLay.rows[glued[at.index].key], end = glued.length ? glueLay.rows[glued[glued.length - 1].key] : null, late = at && at.part >= .5
            lowIndex = at ? at.index + (late ? 1 : 0) : glued.length
            lowMark = r ? {x: r.x, y: r.y + (late ? rowHeight + r.extra : 0) - 1, w: r.w} : end ? {x: end.x, y: end.y + rowHeight + end.extra - 1, w: end.w} : null
        } else lowMark = null
        if (dragOut || overLow) { hold.stop(); overKey = ""; mergeKey = ""; edgeScroll.stop(); return }
        const at = rowAt(dragX, y), over = at && listed[at.index], part = at ? at.part : 0
        // The edges of a row are the places before and after it.
        const before = part < .2, after = part > .8
        dropOut = !over || over.view === null || over.view !== drag.view
        const inside = over && over.key !== drag.key && !over.low && !drag.low && !over.hover && !drag.hover && !before && !after && (over.kind === "gap" || !full(over.view, drag)) ? over.key : ""
        if (inside && over.kind === "gap") { hold.stop(); overKey = ""; mergeKey = inside }
        else if (inside !== overKey || mergeKey !== inside && !hold.running) { overKey = inside; mergeKey = ""; inside ? hold.restart() : hold.stop() }
        // Two columns: the place it takes. One column, or inside its own group: the line between two rows.
        const land = broad && dropOut ? Logic.landing(listed, drag.key, list.width, rowHeight, Px.at, unfolds, x === undefined ? dragX : x, y + list.contentY) : null
        const near = at || (listed.length ? {index: y < 0 ? 0 : listed.length - 1, part: y < 0 ? 0 : 1} : null), r = near && listLay.rows[listed[near.index].key]
        dropIndex = land ? land.index : !at ? (y < 0 ? 0 : listed.length) : at.index + Math.round(part)
        dropMark = land ? {x: land.x, y: land.y, w: land.w - Px.gap, h: rowHeight - Px.gap, box: true} : r ? {x: r.x, y: Math.max(0, r.y + (near.part >= .5 ? rowHeight + r.extra : 0) - 1), w: r.w, h: 2} : null
        edgeScroll.running = (y < 20 && list.contentY > 0) || (y > list.height - 20 && list.contentY < list.contentHeight - list.height)
    }
    function dragEnd() {
        const item = drag, target = items.find(i => i.key === mergeKey), index = dropIndex, rows = listed, to = overSpace, out = dragOut, down = overLow, below = lowIndex, leave = dropOut
        cancelDrag()
        if (down) {
            if (!item.low) { refresh(); return lowPut(items.find(i => i.key === item.key), 0, below) }
            const next = glued[below]
            order = Logic.moved(order, item.key, next ? order.indexOf(next.key) : order.indexOf(glued[glued.length - 1].key) + 1)
            return refresh()
        }
        if (item.low && !out && !to) { order = Logic.moved(order, item.key, orderAt(index)); return lowEnd(item) }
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
    function cancelDrag() { drag = null; dragOut = null; overLow = false; lowIndex = -1; lowMark = null; overSpace = ""; overKey = ""; mergeKey = ""; dropIndex = -1; hold.stop(); edgeScroll.stop() }
    Timer { id: hold; interval: 500; onTriggered: root.mergeKey = root.overKey }
    Timer {
        id: edgeScroll; interval: 16; repeat: true
        onTriggered: { root.scrollTo(list.contentY + (root.dragY < 20 ? -6 : 6)); root.dragMove(root.dragY, root.overSpace) }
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
                refresh(); lowLook(); askSounds(); if (popups.length) welcome()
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
    function askClaude(question) {
        const goOn = talkShown && talk && talk.id && !talk.failed
        if (!question || asking.running) return
        talk = {id: goOn ? talk.id : "", busy: true, failed: false, doing: "…", turns: (goOn ? talk.turns : []).concat([{question: question, answer: ""}])}
        talkShown = true; query = ""; address.text = ""; listing = true
        asking.question = question; asking.command = [tool, "ask", "new"].concat(goOn ? [talk.id] : []); asking.stdinEnabled = true; asking.running = true
    }
    Process {
        id: asking
        property string question
        onStarted: { write(question + "\n"); stdinEnabled = false }
        stdout: SplitParser { onRead: line => { if (root.talk) root.talk = Logic.heard(root.talk, line) } }
        onExited: code => { if (root.talk && root.talk.busy) root.talk = Logic.heard(root.talk, JSON.stringify({type: "result", is_error: true, result: root.talk.turns[root.talk.turns.length - 1].answer || "Claude did not answer. Check the connection, or open a terminal and type: claude"})) }
    }
    function talkOn() { const id = talk.id; endEdit(); terminal([tool, "ask", "resume", id]) }

    // "light" or "sound", for a moment after their keys.
    property string flashed: ""
    function flash(which) { flashed = which; flashEnd.restart() }
    Timer { id: flashEnd; interval: 1200; onTriggered: root.flashed = "" }

    // ---- Panels: one at a time, opening under the first lines, over the tabs, which do not move -
    // Left by their cross, Escape, their icon again, or a click anywhere else.
    property bool paged: false
    property string cameFrom: ""
    function show(name) {
        if (page === name) return leavePage()
        const fold = !expanded || foldBack
        cameFrom = page === "settings" ? page : ""
        expanded = true; page = name; endEdit(); foldBack = fold
        // A panel with a field of its own is ready to be typed in.
        if (sheetPage.item && sheetPage.item.begin) sheetPage.item.begin()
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
        send("activate_tab", {id: t.id}); send("navigate_active", {id: t.id, url: url})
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
        // An empty new tab is used rather than opening a second one. The page that has the keyboard is always named: left alone,
        // Chrome takes its last window with tabs, never a page shown in the bar.
        if (fresh && !(activeTab && /^chrome:\/\/new/i.test(activeTab.url))) { if (online) { opening = tabs.map(t => t.id); openingEnd.restart() } createTab(url) } else send("navigate_active", Object.assign({url: url}, here))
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
        else if (row.kind === "file") { endEdit(); run([tool, "files", "open", row.file.path, row.file.project ? "project" : "file"]) }
        else if (row.kind === "sum") { endEdit(); run(["wl-copy", "--", row.value]) }
        else newPage()
    }
    function submit() { talking ? askClaude(address.text.trim()) : choosing && choices[choice] ? choose(choices[choice]) : goTo(Logic.toUrl(address.text)) }

    // Every command of the bar once: all are found by name in the field, the usual ones are tiles of the settings.
    readonly property var actions: [
        // French words are kept as search aliases.
        {id: "wifi", group: "link", tile: "Wi-Fi", text: "Wi-Fi", words: "network internet reseau connexion", glyph: "wifi", on: !!status.network, run: () => show("wifi")},
        {id: "bluetooth", group: "link", tile: "Bluetooth", text: "Bluetooth", words: "headphones device casque", glyph: "bluetooth", run: () => show("bluetooth")},
        {id: "tailscale", group: "link", tile: "Tailscale", text: "Tailscale", words: "vpn", glyph: "network", on: !!status.ip, run: () => run(["tailscale", status.ip ? "down" : "up"])},
        {id: "phone", group: "link", tile: "Phone", text: "Phone", words: "kde connect telephone portable mobile android ring sonner envoyer", glyph: "smartphone", run: () => show("phone")},
        {id: "sound", text: "Sound", words: "volume mixer applications output microphone son melangeur casque micro", glyph: "volume-2", run: () => show("sound")},
        {id: "mute", text: sink && sink.audio && sink.audio.muted ? "Sound on" : "Mute", words: "silence volume couper son muet", glyph: "volume-x", run: () => { if (sink && sink.audio) sink.audio.muted = !sink.audio.muted }},
        {id: "drive", text: "Google Drive", words: "files cloud fichiers", glyph: "cloud", on: !!status.drive, run: () => run(["systemctl", "--user", "restart", "rclone-drive.service"])},
        {id: "area", group: "take", tile: "Area", text: "Capture an area", words: "screenshot zone", glyph: "crop", run: () => run(["vanta-shot", "area"])},
        {id: "screen", group: "take", tile: "Screen", text: "Capture the screen", words: "screenshot ecran", glyph: "camera", run: () => run(["vanta-shot", "full"])},
        {id: "text", group: "take", tile: "Text", text: "Copy text from the screen", words: "ocr read image lire texte copier extraire", glyph: "scan-text", run: () => run(["vanta-shot", "text"])},
        {id: "video", group: "take", tile: recorder.running ? "Stop" : "Record", text: recorder.running ? "Stop recording" : "Record the screen", words: "video film", glyph: recorder.running ? "square" : "video", on: recorder.running, run: () => { recorder.running ? recorder.signal(2) : recorder.running = true }},
        {id: "lock", group: "power", tile: "Lock", text: "Lock the screen", words: "verrouiller session", glyph: "lock", run: () => run(["vanta-lock"])},
        {id: "keys", text: "Keyboard shortcuts", words: "help raccourcis touches", glyph: "keyboard", on: page === "keys", run: () => show("keys")},
        {id: "clock", text: "Date and time", words: "clock seconds format heure horloge", glyph: "clock", run: () => show("clock")},
        {id: "low", text: (currentItem() || {}).low ? "Open this page large again" : "Show this page in the bar", words: "picture in picture pip mini video player small keep in sight bas image incrustation", glyph: "picture-in-picture-2", run: () => lowToggle()},
        {id: "space", text: "New space", words: "group workspace espace groupe", glyph: "layers", run: () => newSpace(null)},
        {id: "restart-chrome", text: "Restart Chrome", words: "browser relaunch update redemarrer relancer navigateur chrome://restart", glyph: "rotate-cw", run: () => restartChrome()},
        {id: "chrome-settings", text: "Chrome settings", words: "options preferences reglages parametres navigateur browser", glyph: "settings", run: () => chromePage("settings")},
        {id: "chrome-sites", text: "Chrome site permissions", words: "options camera micro notifications pop-ups picture autorisations sites reglages", glyph: "settings", run: () => chromePage("settings/content")},
        {id: "chrome-extensions", text: "Chrome extensions", words: "options add-ons modules", glyph: "puzzle", run: () => chromePage("extensions")},
        {id: "chrome-passwords", text: "Chrome passwords", words: "options mots de passe motdepasse", glyph: "key-round", run: () => chromePage("password-manager/passwords")},
        {id: "chrome-downloads", text: "Chrome downloads", words: "telechargements fichiers", glyph: "download", run: () => chromePage("downloads")},
        {id: "chrome-history", text: "Chrome history", words: "historique", glyph: "history", run: () => chromePage("history")},
        {id: "gather", text: "Gather all tabs", words: "chrome window regrouper", glyph: "minimize-2", run: () => send("merge_panes")},
        {id: "suspend", group: "power", tile: "Sleep", text: "Sleep", words: "suspend veille", glyph: "bed", power: true},
        {id: "hibernate", text: "Hibernate", words: "hiberner", glyph: "snowflake", power: true},
        {id: "reboot", group: "power", tile: "Restart", text: "Restart the computer", words: "reboot redemarrer", glyph: "rotate-cw", power: true},
        {id: "poweroff", group: "power", tile: "Shut down", text: "Shut down the computer", words: "power off eteindre arreter", glyph: "power", power: true},
        {id: "battery", text: "Battery", words: "power charge batterie", glyph: "battery", run: () => show("battery")},
        {id: "keylight", text: "Keyboard light", words: "keys backlight clavier touches eclairage retroeclairage", glyph: "keyboard", run: () => { if (keyLight) setKeyLight((keyLight.value + 1) % (keyLight.max + 1)) }},
        {id: "clipboard", text: "Clipboard", words: "copy paste history presse papiers coller", glyph: "clipboard", run: () => show("clipboard")},
        {id: "reopen", text: "Reopen closed tab", words: "chrome undo rouvrir onglet annuler", glyph: "undo-2", run: () => undoClose()},
    ].concat(spaces.map(s => ({id: "space-" + s.id, text: s.name, words: "space espace", glyph: "layers", run: () => goSpace(s.id)}))).filter(a => personal || ["keys", "clock", "space", "gather", "reopen"].includes(a.id) || /^space-/.test(a.id))
    // The panel leaves the picture before it is taken.
    function act(a) { if (a.group === "take" || a.id === "lock") leavePage(); a.power ? power(a.id) : a.run() }

    // ---- Clipboard: Super+V lists what was copied; choosing pastes it ---------------------
    property var clips: []
    function clipRead(line) {
        try { const c = JSON.parse(line); clips = (c.forget ? [] : [c]).concat(clips.filter(o => o.id !== (c.forget || c.id))) } catch(e) {}
    }
    function clipPaste(c) {
        const w = focused; leavePage()
        run([tool, "clip", "paste", c.id, w && /^(foot|kitty|footclient|alacritty)/i.test(w.class) ? "CTRL SHIFT" : "CTRL", w ? w.address : ""])
    }
    function clipForget(c) { clips = clips.filter(o => o.id !== c.id); run([tool, "clip", "forget", c.id]) }
    Process { running: root.personal; command: [root.tool, "clip", "watch"]; stdout: SplitParser { onRead: line => root.clipRead(line) } }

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
    // What its controls show: buttons, volume, and a line with the time when what it plays has an end.
    function deckParts(i) {
        if (!i.deck || !personal || !expanded) return null
        const h = heard.rows[i.key], s = i.sound, p = h && h.player, inPage = !!s && s.playing !== undefined
        const strip = !!s || !!p && i.kind !== "tab" && p.volumeSupported && p.canControl || !!(h && h.nodes.length && h.nodes[0].audio)
        const time = inPage ? s.duration > 0 : !!p && p.positionSupported && p.lengthSupported && p.length > 0 && p.length < 360000
        return inPage || p || strip ? {buttons: inPage || !!p, strip: strip, time: time} : null
    }
    function deckTall(i) { const p = deckParts(i); return p ? rowHeight * (p.time && !flatRow(i) ? 2 : 1) : 0 }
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
    // A video that nobody sees is put behind another page after a while, and keeps only its sound.
    readonly property string unseen: { const t = online && !starting ? Logic.tuckable(all, tabs) : null; return t ? JSON.stringify(t) : "" }
    Timer { interval: 5000; running: root.unseen !== ""; onTriggered: root.send("tuck", JSON.parse(root.unseen)) }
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
        const line = dividers.find(l => l.key === "main")
        if (line) { resizePane(line, Logic.nextRatio((line.at - line.from) / line.size, by)); settled.restart() }
    }
    component Key: GlobalShortcut { appid: "vanta" }
    Key { name: "open"; onPressed: root.choosing && root.listing ? root.endEdit() : root.edit(true) }
    // The Windows key alone, told on release: a short press opens the list, holding it shows the row numbers.
    property bool numbers: false
    property double heldSince: 0
    Timer { id: numbersEnd; interval: 10000; onTriggered: root.numbers = false }
    Key { name: "hold"; onPressed: { root.heldSince = Date.now(); root.numbers = true; numbersEnd.restart() } onReleased: { root.numbers = false; root.tabEnd() } }
    Key { name: "alt"; onReleased: root.tabEnd() }
    Key { name: "tab"; onPressed: root.tabStep(1) }
    Key { name: "tabback"; onPressed: root.tabStep(-1) }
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
    Key { name: "turn"; onPressed: root.turnKey() }
    Key { name: "swapleft"; onPressed: root.exchange(-1) }
    Key { name: "swapright"; onPressed: root.exchange(1) }
    Key { name: "pane"; onPressed: root.newPane() }
    Key { name: "merge"; onPressed: root.send("merge_panes") }
    Key { name: "bar"; onPressed: root.toggle() }
    Key { name: "night"; onPressed: root.night(root.kelvin === 6500 ? 3000 : 6500) }
    Key { name: "settings"; onPressed: root.show("settings") }
    Key { name: "keys"; onPressed: root.show("keys") }
    Key { name: "undo"; onPressed: root.undoClose() }
    Key { name: "click"; onPressed: root.clicked() }
    Key { name: "louder"; onPressed: { root.nudgeSound(1); root.flash("sound") } }
    Key { name: "quieter"; onPressed: { root.nudgeSound(-1); root.flash("sound") } }
    Key { name: "brighter"; onPressed: { root.nudgeLight(1); root.flash("light") } }
    Key { name: "darker"; onPressed: { root.nudgeLight(-1); root.flash("light") } }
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
    // ---- Sound and light ---------------------------------------------------------------
    // Keys of the keyboard: the same steps as the wheel, down to 1 %, then silence.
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
    readonly property real screenWide: panel.screen ? panel.screen.width : 1280
    // As wide as wanted while a page beside it keeps the 500 that Chrome needs. Pulled further than the middle of what is
    // left, the bar takes the whole screen.
    readonly property real barMost: Math.max(240, screenWide - 500)
    // The whole screen: no page beside, no tab chosen in the list, only the stack of the bar. A tab that is opened, whoever
    // opens it, brings the bar back to its width; so do its edge, the button and the key that folds it.
    property bool filled: false
    property string filledBack: ""
    // Late news about the page that was left do not count.
    Timer { id: fillHold; interval: 500; onTriggered: root.refresh() }
    // The pages are left, or come back, once the edge is let go: a change of page would take the pointer away from it.
    property bool cleared: false
    function fill() {
        if (filled) return
        if (!cleared) { const now = backItem(); filledBack = now ? now.key : "" }
        filled = true
        // (it will come back as wide as it was, not as it became on the way)
        if (sizing) barWidth = widthBefore
        else settleFill()
    }
    function unfill() { if (!filled) return; filled = false; if (!sizing) settleFill() }
    function settleFill() {
        if (filled === cleared) return
        cleared = filled
        if (!filled) { const back = all.find(i => i.key === filledBack && !i.low) || lastItem(); if (back) open(back); return }
        fillHold.restart(); page = ""; endEdit()
        for (const f of floats) if (f.shown) putAway(f.address)
        blank = true; dispatch(['hl.dsp.focus({workspace="emptynm"})'].concat(lowFront && valid(lowFront.address) ? [focusCall(lowFront.address)] : [])); refresh()
    }
    // The room beside the bar: vanta_room() of our hyprland.lua gives it to the view on the screen only. A reserved area would
    // change all pages at each step while the edge is pulled, hidden ones too. Without that function: a reserved area.
    // One order at a time, the last width wins. A bar that grows is drawn first and covers the page for a picture or two; one that
    // gets narrower lets the page come first: never a hole between the two.
    property real roomGiven: 0
    Timer { id: roomSoon; interval: 25; onTriggered: root.giveRoom() }
    property bool roomRefused: false
    property real roomAsked: 0
    property bool roomLate: false
    function giveRoom() {
        if (Date.now() - roomAsked < 1500) { roomLate = true; return }
        roomAsked = Date.now(); roomGiven = panel.narrow
        hypr.ask("eval vanta_room(" + Math.round(panel.narrow) + ', "' + (panel.screen ? panel.screen.name : "") + '")', text => {
            roomAsked = 0; roomRefused = !/^ok/.test(text)
            if (roomLate) { roomLate = false; giveRoom() }
        })
    }
    // Its edge, pulled by itself or with the lines that meet it.
    property real edgeWanted: 0
    property int widthBefore: 240
    function edgeTake() { sizing = true; edgeWanted = panel.width; widthBefore = barWidth }
    function edgeTo(w) { edgeWanted = w; if (!edgeRate.running) edgeRate.start() }
    function edgeEnd() {
        if (!sizing) return
        edgeRate.stop(); if (Math.abs(edgeWanted - panel.width) > 1) sizeBar(edgeWanted)
        sizing = false; settleFill(); setting("set_bar", {width: barWidth, compact: !expanded})
    }
    Timer { id: edgeRate; interval: 33; onTriggered: root.sizeBar(root.edgeWanted) }
    // The line above the stack of the bar, in the same way. `by`: how much higher.
    property var stackHeld: null
    function stackTake() {
        const s = spots[0]
        if (!s) return
        stackHeld = {own: s.h, least: lowLeast(lowFront), most: Math.max(0, list.height - Math.min(2, listLay.count) * rowHeight)}
        lowPulled = true; lowSize(s.h)
    }
    function stackTo(by) { const h = stackHeld; if (h) lowSize(h.own + Px.at(Math.max(h.least - h.own, Math.min(h.most, by)))) }
    function stackEnd() { if (!stackHeld) return; stackHeld = null; lowPulled = false; inSight.restart(); refresh() }
    function sizeBar(w) {
        if (expanded !== w >= 110) { page = ""; endEdit(); expanded = w >= 110 }
        if (w > (barMost + screenWide) / 2) return fill()
        if (filled) unfill()
        if (expanded) barWidth = Math.abs(w - 240) <= 12 ? 240 : Math.round(Math.max(180, Math.min(barMost, w)))
    }
    function toggle() { if (filled) return unfill(); expanded = !expanded; page = ""; endEdit(); setting("set_bar", {compact: !expanded}) }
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
        command: [root.tool, "stop", String(pid)]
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
        command: [root.tool, "link"]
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
            if (text === windowsText) { if (fitLate) { gridFit(); arrange() } return lowSettle() }
            try { windows = trayMenus(spareOut(JSON.parse(text))); windowsText = text; refresh(); spareTaken(); welcome(); gridFit(); arrange(); pushOut(); settleFloats(); lowSettle() } catch(e) { console.warn(e) }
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
            if (message.startsWith("configreloaded")) root.giveRoom()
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
        Component.onCompleted: { takeScale(); root.giveRoom() }
        function takeScale() { if (devicePixelRatio > 0) Px.dpr = devicePixelRatio }
        // Between two blocks: one pixel, two only from a zoom of 200 % or on a very dense screen, and so on.
        Binding { target: Px; property: "gap"; value: { const mm = panel.screen ? panel.screen.physicalPixelDensity : 0; return Math.max(1, Math.floor(Px.dpr + .01), Math.min(4, Math.round(.16 * (mm > 1 ? mm * Px.dpr : 6)))) / Px.dpr } }
        anchors { left: true; top: true; bottom: true }
        // (what is beside keeps its size under a bar that takes the whole screen)
        readonly property real narrow: root.expanded ? Math.min(Math.max(root.barWidth, root.lowNeed), root.barMost) : 32
        implicitWidth: root.filled ? root.screenWide : narrow
        // (the pages beside it have moved, and nothing says so)
        onNarrowChanged: { if (narrow > root.roomGiven) { if (!roomSoon.running) roomSoon.start() } else root.giveRoom(); settled.restart() }
        exclusiveZone: root.roomRefused ? narrow : 0
        // Its background leaves a hole where a page of the bar lies: seen and clicked through it.
        color: "transparent"
        mask: root.holes.length ? holed : null
        // (its last pixels on the right are the handle)
        component Hole: Region {
            property int nth
            readonly property var one: root.holes[nth] || null
            y: one ? Math.ceil(one.from) : 0; width: one ? Math.floor(root.lowWide) - 8 : 0; height: one ? Math.max(0, Math.floor(one.to) - Math.ceil(one.from)) : 0; intersection: Intersection.Subtract
        }
        Region { id: holed; width: panel.width; height: panel.height; Hole { nth: 0 } }
        Repeater { model: root.walls.length; delegate: Rectangle { required property int index; readonly property var one: root.walls[index] || {y: 0, h: 0}; y: one.y; width: panel.width; height: one.h; color: "#0b0b0e" } }
        Rectangle { visible: root.holes.length > 0; x: root.lowWide; width: Px.gap; height: parent.height; color: "#0b0b0e" }
        WlrLayershell.layer: root.covered ? WlrLayer.Bottom : WlrLayer.Top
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
        // A press outside of what is being typed, or under a panel, leaves it and still reaches what is under the pointer.
        Item {
            id: catcher
            z: 5; anchors.fill: parent
            PointHandler {
                acceptedButtons: Qt.AllButtons
                onActiveChanged: {
                    if (!active) return Qt.callLater(() => { if (root.paged && root.page === "" && !root.editing) root.endEdit() })
                    if (point.pressPosition.y > levels.y + levels.height) levels.kept = levels.near = false
                    const p = point.pressPosition, f = catcher.Window.activeFocusItem, q = f ? f.mapFromItem(catcher, p.x, p.y) : null
                    if (root.editing && q && !(q.x >= 0 && q.y >= 0 && q.x < f.width && q.y < f.height) && (f.loose || root.page === "" && !root.choosing)) { if (root.page === "") root.paged = true; root.editing = false; keepFocus.forceActiveFocus() }
                    if (root.page !== "" && p.y > drop.y + drop.height && p.y < body.y + bottom.y) root.page = ""
                }
            }
        }


        // The same line runs between the bar and what is on its right.
        Column {
            id: head
            width: parent.width - Px.gap

            // First line: the time, then what goes on. One surface, only what is under the pointer is a block.
            // In a small bar the time has a line of its own, and the signs share the next one equally, like the actions.
            Item {
            id: top
            width: parent.width; height: foot.y + foot.height
            Rectangle { visible: root.expanded; anchors.fill: parent; color: "#1c1c21" }
            FontMetrics { id: dateSize; font.pixelSize: 14 }
            component Clock: MouseArea {
                id: dateHit
                implicitHeight: foot.tall; hoverEnabled: true
                onClicked: root.show("clock")
                Rectangle { anchors.fill: parent; color: root.page === "clock" ? "#2b2b33" : dateHit.containsMouse ? "#212127" : "#1c1c21" }
                Text {
                    anchors.fill: parent; leftPadding: root.expanded ? 12 : 0; horizontalAlignment: root.expanded ? Text.AlignLeft : Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
                    // The time stands out from the rest.
                    text: root.expanded ? Logic.timed(Logic.shorter(root.clockText, dateHit.width - 14, t => dateSize.advanceWidth(t)), dateHit.containsMouse || root.page === "clock" ? "#d4d4da" : "#8b8b94") : Qt.formatDateTime(clock.date, "HH:mm"); textFormat: Text.StyledText
                    color: "#ffffff"; font { pixelSize: root.expanded ? 14 : 10; features: ({tnum: 1}) }
                }
            }
            Clock { visible: foot.tight; width: parent.width; height: Px.at(36) }
            Cells {
                id: foot
                y: tight ? Px.at(36) + Px.gap : 0; width: parent.width
                readonly property int cell: !root.expanded ? 28 : panel.width < 320 ? 30 : 38
                readonly property int tall: root.expanded ? 36 : 28
                down: !root.expanded
                // Light and sound are lines on it when there is room for them beside all the rest, one button otherwise.
                readonly property bool levels: root.expanded && root.personal && (root.brightness >= 0 || !!root.sink && !!root.sink.audio)
                readonly property real dateWide: Math.ceil((dateSize.advanceWidth(root.clockText) + 28) / 8) * 8
                readonly property real rest: root.tray.length * (cell + Px.gap) + (chargeHit.visible ? chargeHit.implicitWidth : 0) + cell * 3 + 20
                readonly property bool wide: levels && width - rest - dateWide >= 250
                readonly property bool tight: root.expanded && width - rest - dateWide < (levels ? cell : 0)
                Clock { visible: !foot.tight; property real share: foot.wide ? 0 : 1; property real own: foot.wide ? foot.dateWide : 0 }
                component Light: Gauge {
                    visible: root.brightness >= 0; lit: root.flashed === "light"
                    // Its sign is the night light.
                    glyph: root.kelvin === 6500 ? "sun" : "moon"; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); onOther: root.show("settings")
                    value: Math.max(1, root.brightness); onPicked: v => root.setLight(v)
                }
                component Volume: Gauge {
                    readonly property var audio: root.sink ? root.sink.audio : null
                    visible: !!audio; lit: root.flashed === "sound"
                    off: !!audio && audio.muted; glyph: off ? "volume-x" : value < 34 ? "volume" : value < 67 ? "volume-1" : "volume-2"
                    onTapped: audio.muted = !audio.muted; onOther: root.show("sound")
                    value: audio ? audio.volume * 100 : 0; onPicked: v => { audio.muted = false; audio.volume = v / 100 }
                }
                Loader { active: foot.wide; visible: active; property real share: 2; sourceComponent: Cells { Light {} Volume {} } }
                // One block of their own: what comes later stays at this place.
                Cells {
                    property real own: root.tray.length * foot.cell + (root.tray.length - 1) * Px.gap
                    visible: root.tray.length > 0; share: 0; down: foot.down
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
                // The menu: each sign opens its panel, right under light and sound, and a line marks the open one.
                component Entry: Tool {
                    property string opens
                    property real share: foot.tight ? 1 : 0
                    implicitWidth: Math.max(foot.cell, badge !== "" ? foot.cell + 12 : 0); implicitHeight: foot.tall
                    size: root.expanded ? 18 : 16; idle: "#a5a5ae"; on: root.page === opens; onClicked: root.show(opens)
                    Rectangle { visible: root.expanded && parent.on; width: parent.width; height: 2; anchors.bottom: parent.bottom; color: root.accent }
                }
                // Under the pointer it unfolds both over the line below; a click keeps them there. The wheel on it is the sound.
                Tool {
                    id: levelsKey
                    visible: foot.levels && !foot.wide; property real share: foot.tight ? 1 : 0; implicitWidth: foot.cell; implicitHeight: foot.tall; idle: "#a5a5ae"; on: levels.visible
                    glyph: root.sink && root.sink.audio && root.sink.audio.muted ? "volume-x" : "sliders-horizontal"
                    onClicked: { levels.kept = !levels.kept; levels.near = levels.kept }
                    onWheel: wheel => { root.nudgeSound(wheel.angleDelta.y > 0 ? 1 : -1); root.flash("sound") }
                }
                Entry {
                    id: chargeHit
                    opens: "battery"; visible: root.hasBattery
                    implicitWidth: Math.max(foot.cell, root.expanded ? chargeRow.implicitWidth + 16 : 0); implicitHeight: root.expanded ? foot.tall : 34
                    readonly property color ink: on || containsMouse || root.unplugged && root.charge <= 15 ? "#ffffff" : idle
                    Grid {
                        id: chargeRow
                        anchors.centerIn: parent
                        columns: root.expanded ? 2 : 1; columnSpacing: 5; horizontalItemAlignment: Grid.AlignHCenter; verticalItemAlignment: Grid.AlignVCenter
                        // Plugged in: the battery with its bolt while it fills, the plug alone once held at its limit. Otherwise its level, drawn.
                        Sign { visible: root.powerState === "charging" || root.powerState === "held"; name: root.powerState === "held" ? "plug" : "battery-charging"; size: root.expanded ? 20 : 18; color: chargeHit.ink }
                        Item {
                            visible: root.powerState !== "charging" && root.powerState !== "held"; width: 21; height: 11
                            Rectangle { width: 19; height: 11; radius: 2; color: "transparent"; border { width: 1; color: chargeHit.ink } }
                            Rectangle { x: 20; y: 4; width: 1; height: 3; color: chargeHit.ink }
                            Rectangle { x: 2; y: 2; height: 7; width: Math.max(1, Math.round(15 * Math.min(100, root.charge) / 100)); color: chargeHit.ink }
                        }
                        Text { visible: root.powerState !== "held"; text: root.charge; color: chargeHit.ink; font { pixelSize: root.expanded ? 12 : 10; features: ({tnum: 1}) } }
                    }
                }
                Entry { visible: root.personal; opens: "notes"; glyph: root.quiet ? "bell-off" : "bell"; badge: root.expanded && root.notes.length ? String(root.notes.length) : ""; idle: root.notes.length ? "#ffffff" : "#a5a5ae" }
                Entry { visible: root.expanded && root.personal; opens: "clipboard"; glyph: "clipboard" }
                // Folded, there is no room for a level: only the night light.
                Tool { visible: !root.expanded || !root.personal || root.brightness < 0; implicitWidth: foot.cell; implicitHeight: foot.tall; size: root.expanded ? 18 : 16; idle: "#a5a5ae"; glyph: "moon"; on: root.kelvin !== 6500; onClicked: root.night(root.kelvin === 6500 ? 3000 : 6500) }
                Entry { opens: "settings"; glyph: "settings"; on: root.page === "settings" || root.cameFrom !== "" && root.page !== "" }
                // Folding is in the settings; unfolding has to be here.
                Tool { visible: !root.expanded; implicitWidth: foot.cell; size: root.expanded ? 18 : 16; implicitHeight: foot.tall; glyph: "chevrons-right"; onClicked: root.toggle() }
            }
            }
            Item { width: 1; height: Px.gap }
            // Then what is done all the time: something new, this page, and where to go.
            Item {
            width: parent.width; height: !root.expanded ? cells.height : goField.y + goField.height
            // (what is left under the actions while a long address is written)
            Rectangle { visible: root.broad; anchors { fill: parent; leftMargin: cells.x } color: "#1c1c21" }
            // The most used actions: five equal cells that never move. Something new, then this page. On the right of "Go to"
            // in a wide bar, above it otherwise.
            Grid {
                id: cells
                readonly property int count: (root.personal ? 5 : 4)
                function edge(i) { return Math.round(i * (Math.floor(head.width * Px.dpr) + Px.gap * Px.dpr) / count) / Px.dpr }
                function cell(i) { return root.broad ? 42 : root.expanded ? cells.edge(i + 1) - cells.edge(i) - Px.gap : head.width }
                columns: root.expanded ? count + (root.filled ? 1 : 0) : 1; spacing: Px.gap
                x: root.broad ? parent.width - width : 0
                Tool { visible: root.personal; width: cells.cell(0); height: Px.at(36); size: 18; glyph: "terminal"; onClicked: root.terminal([]) }
                Tool { width: cells.cell(cells.count - 4); height: Px.at(36); size: 20; glyph: "plus"; onClicked: { if (!root.expanded) { root.expanded = true; root.foldBack = true } root.newPage() } }
                Tool { width: cells.cell(cells.count - 3); height: Px.at(36); size: 18; glyph: root.loading ? "x" : "rotate-cw"; enabled: !!root.activeTab; onClicked: root.loading ? root.stopLoading() : root.reload() }
                Tool { width: cells.cell(cells.count - 2); height: Px.at(36); size: 18; glyph: "arrow-left"; enabled: !!root.activeTab; onClicked: root.send("go_back", root.here) }
                Tool { width: cells.cell(cells.count - 1); height: Px.at(36); size: 18; glyph: "arrow-right"; enabled: !!root.activeTab; onClicked: root.send("go_forward", root.here) }
                Tool { visible: !root.expanded; width: cells.cell(0); height: Px.at(36); size: 18; glyph: "search"; onClicked: root.edit(true) }
                // Where the pages went: they come back from there.
                Tool { visible: root.filled; width: cells.cell(0); height: Px.at(36); size: 18; glyph: "chevrons-left"; onClicked: root.unfill() }
            }

            // Address, and everything that can be opened. While editing, the full address unfolds.
            Item {
                id: goField
                visible: root.expanded
                y: root.broad ? 0 : cells.height + Px.gap; width: root.broad ? cells.x - Px.gap : parent.width; height: root.naming ? nameField.height : address.height
                Field {
                    id: nameField
                    visible: !!root.naming; width: parent.width - (leaver.visible ? leaver.width : 0); height: Px.at(36)
                    hint: root.naming ? root.naming.hint : ""
                    onAccepted: { const n = root.naming, t = text.trim(); root.endEdit(); if (n && t) n.done(t) }
                    Keys.onEscapePressed: root.endEdit()
                }
                Field {
                    id: address
                    glyph: "search"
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
                Glyph { id: leaver; visible: root.editing && (address.focus || nameField.focus); anchors.right: parent.right; width: 40; height: parent.height; size: 18; glyph: "x"; idle: "#c4c4cc"; onClicked: root.endEdit(); Rectangle { anchors.fill: parent; z: -1; color: address.ground } }
            }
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
            Component {
                id: rowOf
                MouseArea {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool merging: root.mergeKey === modelData.key
                    readonly property bool dragged: !!root.drag && root.drag.key === modelData.key
                    readonly property string picture: modelData.kind === "gap" ? "" : modelData.kind === "tab" ? root.favicon(modelData.icon) : root.iconFor(modelData.app)
                    readonly property bool vacant: modelData.kind === "gap"
                    readonly property bool here: vacant && root.blank && root.gapAt === modelData.key
                    readonly property bool numbered: root.numbers && modelData.place < 9 || vacant
                    property real pressX: 0
                    property real pressY: 0
                    readonly property var place: root.listLay.rows[modelData.key] || root.glueLay.rows[modelData.key] || root.nowhere
                    readonly property bool over: hover.hovered
                    readonly property bool flat: root.flatRow(modelData)
                    x: place.x; y: place.y; width: place.w; height: root.rowHeight + place.extra + place.fill; visible: width > 0
                    // Its own line, then what it plays when that is unfolded.
                    readonly property var parts: root.deckParts(modelData)
                    readonly property real tall: root.rowHeight
                    readonly property real optionsTall: root.optionsTall(modelData)
                    readonly property bool asked: root.options === modelData.key
                    readonly property var sounding: root.heard.rows[modelData.key] || null
                    readonly property string sketch: Logic.sketch(modelData, root.windows)
                    // Without the line that ends it, unless its group goes on under it.
                    readonly property real bodyTall: height - (place.down ? 0 : Px.gap)
                    readonly property color ground: modelData.active || here ? lit ? "#32323b" : "#2b2b33" : lit ? "#26262d" : modelData.shown ? "#1e1e24" : vacant ? "transparent" : "#151519"
                    opacity: dragged ? .35 : 1
                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                    preventStealing: true
                    onPressed: mouse => { pressX = mouse.x; pressY = mouse.y }
                    onPositionChanged: mouse => {
                        if (!(pressedButtons & Qt.LeftButton) || vacant) return
                        if (!root.drag && (Math.abs(mouse.y - pressY) > 6 || root.broad && Math.abs(mouse.x - pressX) > 10)) root.drag = modelData
                        if (root.drag) { const out = mapToItem(null, mouse.x, mouse.y); root.dragOut = out.x > panel.width + 30 && !modelData.hover ? {x: root.screenOf.x + out.x, y: root.screenOf.y + out.y} : null; const p = mapToItem(spaceRow, mouse.x, mouse.y), l = mapToItem(list, mouse.x, mouse.y); root.dragMove(l.y, spaceRow.visible && p.y >= 0 && p.y < spaceRow.height && p.x >= 0 && p.x < spaceRow.width ? root.spaces[Math.floor(p.x / spaceRow.width * root.spaces.length)].id : "", l.x) }
                    }
                    onReleased: mouse => {
                        if (root.drag) return root.dragEnd()
                        if (!containsMouse) return
                        if (mouse.button === Qt.LeftButton) modelData.hover && modelData.active ? root.hideFloat(modelData) : root.open(modelData)
                        else if (mouse.button === Qt.MiddleButton) root.close(modelData)
                        else if (!vacant && !modelData.born) root.options = root.options === modelData.key ? "" : modelData.key
                    }
                    onCanceled: root.cancelDrag()
                    HoverHandler { id: hover; onHoveredChanged: if (hovered) root.overRow = row.modelData.key; else if (root.overRow === row.modelData.key) root.overRow = "" }
                    readonly property bool lit: !root.drag && (over || root.overView !== null && Logic.blockOf(modelData) === root.overView)
                    // Where the page is, when it is not alone on the screen: a small map with its own part lit. A click
                    // on the map gives it the whole screen again.
                    MouseArea {
                        id: map
                        visible: root.expanded && row.sketch !== "" && !row.vacant
                        x: root.pictured ? 30 : 5; width: 42; height: row.tall - Px.gap
                        hoverEnabled: true; enabled: !row.modelData.born
                        onClicked: root.options = row.asked ? "" : row.modelData.key
                        Repeater {
                            model: map.visible ? Logic.drawn(row.sketch, 28, 18, 1) : []
                            delegate: Rectangle {
                                required property var modelData
                                x: Px.at(7 + modelData.x); y: Px.at((map.height - 18) / 2 + modelData.y); width: Px.at(modelData.w); height: Px.at(modelData.h)
                                color: modelData.bar ? "#5c5c67" : !modelData.mine ? "#41414a" : map.containsMouse || row.modelData.shown ? "#ffffff" : "#8b8b94"
                                Rectangle { visible: modelData.mine && row.modelData.hover; z: -1; anchors { fill: parent; margins: -Px.gap } color: "#151519" }
                            }
                        }
                    }
                    // What it unfolds, under it and as wide as it is.
                    Loader {
                        y: row.tall; width: parent.width - (row.place.cut ? Px.gap : 0)
                        active: row.asked
                        sourceComponent: Options {
                            flat: row.flat
                            line: root.rowHeight
                            place: root.placeOf(row.modelData); mates: root.matesOf(row.modelData).map(i => i.title); pinned: !!row.modelData.locked; tab: row.modelData.kind === "tab"; spaces: root.otherSpaces(row.modelData)
                            sleepy: tab && !row.modelData.paneActive && !row.modelData.audible && !row.modelData.discarded
                            onPlaced: where => root.putAt(row.modelData, where)
                            onAsked: what => root.askFor(row.modelData, what)
                            onMoved: space => { root.options = ""; root.moveToSpace(row.modelData, space) }
                        }
                    }
                    Timer { interval: 1500; running: row.asked && !row.over; onTriggered: root.options = "" }
                    Loader {
                        id: deck
                        y: row.tall + row.optionsTall; width: parent.width - (row.place.cut ? Px.gap : 0)
                        active: !!row.parts
                        sourceComponent: Deck {
                            line: root.rowHeight; flat: row.flat; buttons: !!row.parts && row.parts.buttons; strip: !!row.parts && row.parts.strip
                            ink: row.over && !root.drag || row.modelData.active ? "#b4b4bc" : "#6b6b75"; tab: row.modelData.kind === "tab"; muted: !!row.modelData.muted; sound: row.modelData.sound || null
                            player: row.sounding ? row.sounding.player : null; nodes: row.sounding ? row.sounding.nodes : []
                            onTold: what => root.setSound(row.modelData.id, what)
                            onSilenced: root.send("mute_tab", {id: row.modelData.id})
                        }
                    }
                    // Every row is a block of its own, with its controls; pages shown together are one block. An empty place is a hole.
                    Rectangle { z: -2; width: parent.width - (row.place.cut ? Px.gap : 0); height: row.bodyTall; color: row.ground }
                    // What is on screen has a white edge. Shown together: one continuous edge.
                    Rectangle { z: 1; width: 3; height: row.bodyTall; color: row.modelData.active || row.here ? root.accent : "#55555e"; visible: (row.modelData.shown || row.here) }
                    Rectangle { z: 1; width: 3; height: row.bodyTall; color: "#3a3a42"; visible: row.modelData.block !== "" && !row.modelData.shown }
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
                    Sign { visible: root.pictured && face.status !== Image.Ready && !row.numbered; x: 10; width: 16; height: row.tall; name: "globe"; size: 16; color: "#55555e" }
                    Text { visible: row.numbered && (root.pictured || row.vacant); x: 10; width: 16; height: row.tall; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.modelData.place + 1; color: row.vacant && !root.numbers && !row.here && !row.over ? "#44444c" : "#ffffff"; font { pixelSize: 13; weight: Font.Bold } }
                    Text {
                        visible: root.expanded
                        height: row.tall
                        anchors { left: parent.left; leftMargin: map.visible ? map.x + map.width : root.pictured || row.vacant ? 35 : 12; right: tools.left; top: parent.top }
                        verticalAlignment: Text.AlignVCenter
                        text: row.merging ? (row.vacant ? "Put it here" : root.drag && row.modelData.view !== null && root.drag.view === row.modelData.view ? "Exchange them" : "Show together") : row.vacant ? "Empty" : row.modelData.title
                        elide: Text.ElideRight; textFormat: Text.PlainText
                        font.pixelSize: 14
                        color: row.modelData.shown || row.lit || row.over || row.merging || row.here ? root.ink : row.vacant ? "#44444c" : row.modelData.discarded ? "#6b6b75" : "#b4b4bc"
                    }
                    Row {
                        id: tools
                        visible: root.expanded
                        height: row.tall
                        anchors { right: parent.right; top: parent.top }
                        // From the right: the cross, the arrow, the sound. The first two are always there, the sound when there is some.
                        // One sign of sound at a time: once its controls are open, they have it, and here a quiet line folds them.
                        Glyph { visible: root.personal && !row.vacant && (!!row.sounding || row.modelData.deck); width: 30; height: parent.height; size: 16; idle: row.parts ? (row.over ? "#c4c4cc" : "#55555e") : row.over || row.modelData.active ? "#b4b4bc" : "#6b6b75"; glyph: row.parts ? "minus" : row.modelData.muted || row.modelData.sound && row.modelData.sound.muted ? "volume-x" : "volume-2"; onClicked: root.deck(row.modelData) }
                        // It points where the choices unfold: down in the list, up in the stack of the bar, which grows from the bottom.
                        Glyph { visible: !row.vacant && !row.modelData.born && (row.asked || !row.modelData.locked); width: 30; height: parent.height; size: 16; idle: row.asked ? "#ffffff" : row.over ? "#c4c4cc" : "#55555e"; glyph: row.asked === !!row.modelData.low ? "chevron-down" : "chevron-up"; onClicked: root.options = row.asked ? "" : row.modelData.key }
                        // Without pictures the number takes the place of the cross.
                        Text { visible: !root.pictured && root.numbers && row.modelData.place < 9 && !row.vacant; width: 32; height: parent.height; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.modelData.place + 1; color: "#ffffff"; font { pixelSize: 14; weight: Font.Bold } }
                        Glyph { visible: !row.modelData.locked && (!row.vacant || row.over) && !(root.numbers && !root.pictured && row.modelData.place < 9); width: 32; height: parent.height; size: 16; idle: row.over ? "#c4c4cc" : "#55555e"; glyph: "x"; onClicked: root.close(row.modelData) }
                    }
                }
            }
            Flickable {
                id: list
                visible: !root.choosing
                anchors { left: parent.left; right: parent.right; top: parent.top; bottom: bottom.top }
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                contentWidth: width; contentHeight: root.listLay.height
                HoverHandler { id: onList }
                Repeater { model: ScriptModel { values: root.listed; objectProp: "key" } delegate: rowOf }
                // More tabs than room: how far the list is. Between the two columns, where it is also pulled; with one column,
                // against the edge of the bar.
                MouseArea {
                    id: thumb
                    readonly property real way: list.height - height
                    property real grip: 0
                    visible: root.expanded && list.contentHeight > list.height + 1; z: .5
                    enabled: root.broad; hoverEnabled: true; preventStealing: true
                    width: 13; height: Px.at(Math.max(28, list.height * list.height / Math.max(1, list.contentHeight)))
                    x: root.broad ? Px.at(list.width / 2) - Px.gap - 6 : list.width - 9
                    y: list.contentY + Px.at(way * Math.min(1, list.contentY / Math.max(1, list.contentHeight - list.height)))
                    onPressed: mouse => grip = mouse.y
                    onPositionChanged: mouse => { if (pressed && way > 0) root.scrollTo((mapToItem(list, 0, mouse.y).y - grip) / way * (list.contentHeight - list.height)) }
                    Rectangle { x: root.broad ? 5 : 6; width: 3; height: parent.height; color: thumb.pressed ? "#ffffff" : thumb.containsMouse ? "#c4c4cc" : onList.hovered || list.moving ? "#8b8b94" : "#4a4a53" }
                }
                Text {
                    visible: root.expanded && !root.tabs.length
                    y: Math.max(list.contentHeight, 0) + 8; width: parent.width; padding: 8
                    wrapMode: Text.Wrap; font.pixelSize: 12; color: "#6b6b75"
                    text: root.online ? "Chrome is ready, with no window open." : root.windows.some(Logic.isChrome) ? "Connecting to Chrome…" : "Chrome is stopped. Open starts it again."
                }
            }

            // Where the dragged row will land, and the row itself under the pointer.
            Rectangle {
                visible: !!root.drag && root.mergeKey === "" && root.overSpace === "" && !root.dragOut && !root.overLow; z: 5
                readonly property var mark: root.dropMark || {x: 0, y: 0, w: 0, h: 0}
                x: mark.x; width: mark.w; height: mark.h; color: mark.box ? "#33ffffff" : root.accent; border { width: mark.box ? 2 : 0; color: root.accent }
                y: Math.min(list.height - 2, Math.max(0, mark.y - list.contentY))
            }
            Rectangle {
                visible: !!root.drag; z: 6; width: root.broad ? Px.at(parent.width / 2) : parent.width; x: Math.max(0, Math.min(parent.width - width, root.dragX - width / 2)); height: root.rowHeight; y: root.dragY - height / 2; color: "#e62b2b33"
                Text { anchors.fill: parent; leftPadding: root.pictured ? 35 : 12; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText; text: !root.drag ? "" : root.dragOut ? "Float here" : root.drag.title; color: "#ffffff"; font.pixelSize: 12 }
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
                    glyph: picture ? "" : modelData.action ? modelData.action.glyph : modelData.kind === "new" ? "plus" : modelData.kind === "ask" || modelData.kind === "talk" ? "message-circle" : modelData.kind === "file" ? (modelData.file.project ? "code" : "file") : modelData.kind === "sum" ? "calculator" : modelData.search ? "search" : modelData.kind === "web" && modelData.key !== "web" ? "history" : "globe"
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
                    Glyph { anchors.right: parent.right; implicitWidth: 30; implicitHeight: 24; size: 15; glyph: "trash-2"; idle: "#6b6b75"; onClicked: root.notes.slice().forEach(n => n.dismiss()) }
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
            // A page was closed: one click brings it back.
            Line {
                id: undo
                visible: root.expanded && root.closed.length > 0; ground: "#1c1c21"
                glyph: "undo-2"; text: root.closed.length ? root.closed[root.closed.length - 1].title : ""; value: "undo"
                onClicked: root.undoClose()
            }
            // Where a row is dropped to be shown in the bar.
            Rectangle {
                visible: !!root.drag && !root.drag.low; height: root.expanded ? Px.at(48) : 32; color: root.overLow ? "#3a3a42" : "#1c1c21"
                Text { visible: root.expanded; anchors.centerIn: parent; width: Math.min(implicitWidth, parent.width - 16); elide: Text.ElideRight; textFormat: Text.PlainText; text: "Show in the bar"; color: root.overLow ? "#ffffff" : "#a5a5ae"; font.pixelSize: 13 }
            }
            // The stack of the bar: its rows, and the page of the one that is chosen.
            Flickable {
                id: glue
                visible: root.glued.length > 0
                contentWidth: width; contentHeight: root.glueLay.height
                height: Px.at(Math.min(root.glueLay.height, body.height - sheet.others))
                clip: true; boundsBehavior: Flickable.StopAtBounds; interactive: contentHeight > height
                Repeater { model: ScriptModel { values: root.glued; objectProp: "key" } delegate: rowOf }
                Rectangle { readonly property var mark: root.lowMark; visible: !!mark; z: 3; x: mark ? mark.x : 0; y: mark ? mark.y : 0; width: mark ? mark.w : 0; height: 2; color: root.accent }
            }
            }
        }
        // Edge of the bar: drag to resize, normal size at 240, all the way left to fold it.
        // The height of the page of the bar: the handle above its stack gives it the room of the list, or gives it back. Double
        // click: its own shape again.
        Sash {
            id: pull
            readonly property var spot: root.spots[0] || null
            property real start: 0
            visible: !!spot && spot.edge >= root.glueTop - 1 && root.page === "" && !root.choosing && !root.drag; z: 2
            vertical: false; mark: 0; width: root.lowWide - 9; height: 14; y: spot ? spot.edge - 5 : 0; lit: root.litLines.includes("stack")
            onPressed: mouse => { start = mapToItem(null, 0, mouse.y).y; root.stackTake() }
            onPositionChanged: mouse => { if (pressed) root.stackTo(start - mapToItem(null, 0, mouse.y).y) }
            onReleased: root.stackEnd()
            onCanceled: root.stackEnd()
            onDoubleClicked: { root.lowSize(0); root.refresh() }
        }
        // Light and sound of a narrow bar, over the line of the actions, which does not move.
        Cells {
            id: levels
            // Opened by a click, or by the pointer that rests on the button and then on them.
            property bool kept: false
            property bool near: false
            readonly property bool wanted: levelsKey.containsMouse || onLevels.hovered || levelsPress.active
            visible: foot.levels && !foot.wide && (near || kept || root.flashed !== ""); z: 4
            y: top.height + Px.gap; width: head.width; height: implicitHeight; down: width < 260
            onWantedChanged: rest_.restart()
            onVisibleChanged: if (!visible) kept = near = false
            Timer { id: rest_; interval: levels.wanted ? 120 : 350; onTriggered: levels.near = levels.wanted }
            Rectangle { z: -1; anchors.fill: parent; color: "#0b0b0e"; MouseArea { anchors.fill: parent; hoverEnabled: true; acceptedButtons: Qt.AllButtons; onWheel: {} } }
            HoverHandler { id: onLevels }
            PointHandler { id: levelsPress }
            Light {}
            Volume {}
        }
        // The panel, right under the first line: over the actions and the tabs, which stay where they are. It is as high as it
        // needs. What it leaves in sight of the list is dimmed, and a click there leaves it.
        Item {
            id: drop
            visible: root.expanded && root.page !== ""; z: 3
            y: top.height + Px.gap; width: parent.width - Px.gap; height: sheet.height + Px.gap
            Rectangle { y: parent.height; width: parent.width; height: Math.max(0, body.y + bottom.y - parent.y - parent.height); color: "#a00b0b0e" }
            Rectangle { anchors.fill: parent; color: "#0b0b0e" }
            MouseArea { anchors.fill: parent; hoverEnabled: true; acceptedButtons: Qt.AllButtons; onWheel: {} }
            Flickable {
                id: sheet
                width: parent.width
                // The pages at the bottom leave their place when there is not enough of it.
                readonly property real others: (zone.visible ? zone.height + Px.gap : 0) + (undo.visible ? undo.height + Px.gap : 0) + Px.gap * 4
                readonly property real space: body.y + body.height - drop.y - others
                readonly property real most: Px.at(Math.min(panel.height * .8, space))
                readonly property real wanted: sheetPage.item ? sheetPage.item.implicitHeight : 0
                height: Px.at(Math.min(wanted, most))
                clip: true; boundsBehavior: Flickable.StopAtBounds; interactive: contentHeight > height
                contentHeight: sheetPage.implicitHeight
                Loader {
                    id: sheetPage
                    active: drop.visible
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
                Component { id: clipsPage; Clips { clips: root.clips; onClosed: root.leavePage(); onChosen: clip => root.clipPaste(clip); onForgotten: clip => root.clipForget(clip); onCleared: { root.clips = []; root.run([root.tool, "clip", "clear"]); root.leavePage() } } }
                // Every notification that was not removed
                Component {
                    id: notesPage
                    Stack {
                        id: notesList
                        property real room: 500
                        Head {
                            text: root.notes.length ? "Notifications" : "No notifications"; onClosed: root.leavePage()
                            Tool { width: Px.at(32); height: Px.at(32); glyph: root.quiet ? "bell-off" : "bell"; on: root.quiet; onClicked: root.quiet = !root.quiet }
                            Tool { width: Px.at(32); height: Px.at(32); visible: root.notes.length > 0; glyph: "trash-2"; onClicked: { root.notes.slice().forEach(n => n.dismiss()); root.leavePage() } }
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
                            Tool { width: Px.at(32); height: Px.at(32); glyph: "keyboard"; onClicked: root.show("keys") }
                            Tool { width: Px.at(32); height: Px.at(32); glyph: "chevrons-left"; onClicked: { root.leavePage(); root.toggle() } }
                        }
                        // Only there when something is stopped and needs a hand.
                        Line { visible: !root.online; glyph: "globe"; text: "Chrome"; value: "start"; onClicked: root.startChrome("") }
                        Line { visible: root.personal && !root.terminalReady; glyph: "terminal"; text: "Terminal"; value: "start"; onClicked: { terminalPoll.restart = true; terminalPoll.running = true } }
                        Line { visible: root.personal && root.status.drive === false; glyph: "cloud"; text: "Google Drive"; value: "start"; onClicked: root.run(["systemctl", "--user", "restart", "rclone-drive.service"]) }
                        Repeater {
                            model: root.workspaces
                            delegate: Cells {
                                id: group
                                required property var modelData
                                Line { glyph: "folder-open"; text: group.modelData.name; onClicked: root.send("restore_workspace", {name: group.modelData.name}) }
                                Tool { glyph: "x"; onClicked: root.setting("delete_workspace", {name: group.modelData.name}) }
                            }
                        }
                        Tiles { visible: root.personal; group: "link" }
                        Tiles { visible: root.personal; group: "take" }
                        Line { visible: !!root.sink; implicitHeight: 34; glyph: "volume-2"; text: "Sound"; value: root.sink ? root.sink.nickname || root.sink.description : ""; onClicked: root.show("sound") }
                        Level { glyph: "moon"; name: "Night light"; unit: " K"; from: 2000; to: 6500; step: 100; fine: 50; onTyping: on => root.typing(on); value: root.kelvin; onTapped: root.night(root.kelvin === 6500 ? 3000 : 6500); onSettled: v => root.night(v > 6400 ? 6500 : Math.round(v / 50) * 50) }
                        // Two or three levels are choices, more of them a line.
                        Cells {
                            visible: !!root.keyLight && root.keyLight.max <= 4; joined: true
                            Label { glyph: "keyboard"; text: "Keyboard light" }
                            Repeater {
                                model: root.keyLight && root.keyLight.max <= 4 ? root.keyLight.max + 1 : 0
                                delegate: Line { required property int index; implicitHeight: 34; centered: true; text: index === 0 ? "Off" : root.keyLight.max === 1 ? "On" : index === root.keyLight.max ? "Full" : root.keyLight.max === 2 ? "Low" : String(index); on: root.keyLight.value === index; onClicked: root.setKeyLight(index) }
                            }
                        }
                        Level { visible: !!root.keyLight && root.keyLight.max > 4; glyph: "keyboard"; name: "Keyboard light"; from: 0; onTyping: on => root.typing(on); value: root.keyLight ? root.keyLight.value / root.keyLight.max * 100 : 0; onTapped: root.setKeyLight(root.keyLight.value ? 0 : root.keyLight.max); onSettled: v => root.setKeyLight(Math.round(v / 100 * root.keyLight.max)) }
                        Repeater {
                            model: root.screens
                            delegate: Cells {
                                id: zoomRow
                                required property var modelData
                                function apply(percent) { zoomSet.command = ["vanta-zoom", "set", String(percent), modelData.name]; zoomSet.running = true }
                                joined: true
                                Label { glyph: "monitor"; text: root.screens.length > 1 ? zoomRow.modelData.name : "Screen zoom" }
                                Tool { implicitWidth: 26; size: 15; ground: "#151519"; glyph: "minus"; onClicked: zoomBar.step(-5) }
                                ZoomBar { id: zoomBar; value: zoomRow.modelData.percent; onPicked: percent => zoomRow.apply(percent) }
                                Tool { implicitWidth: 26; size: 15; ground: "#151519"; glyph: "plus"; onClicked: zoomBar.step(5) }
                                // The value can also be typed.
                                Field {
                                    id: zoomText
                                    property bool loose: true
                                    readonly property int own: 58
                                    share: 0; font.pixelSize: 12
                                    leftPadding: 4; horizontalAlignment: TextInput.AlignRight; ground: "#151519"
                                    readonly property string shown: zoomBar.wanted + " %"
                                    onShownChanged: if (!activeFocus) text = shown
                                    Component.onCompleted: text = shown
                                    onActiveFocusChanged: { if (activeFocus) { root.editing = true; text = String(zoomBar.wanted); selectAll() } else text = shown }
                                    onAccepted: { const v = parseInt(text); focus = false; root.typing(false); if (v) zoomRow.apply(Math.max(50, Math.min(250, v))) }
                                    Keys.onEscapePressed: { focus = false; root.typing(false) }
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
        }
        BarEdge { z: 20; anchors { right: parent.right; top: parent.top; bottom: parent.bottom } width: 9; mark: 3.5 }
    }
    // from: where this part of the handle starts on the screen. It is taken anywhere on it: the edge follows the pointer
    // from where it was.
    component BarEdge: Sash {
        id: edge
        property real from: panel.width - width
        property real grip: 0
        lit: root.litLines.includes("bar")
        onPressed: mouse => { root.edgeTake(); grip = panel.width - from - mouse.x }
        onPositionChanged: mouse => { if (pressed) root.edgeTo(from + mouse.x + grip) }
        onReleased: root.edgeEnd()
        onCanceled: root.edgeEnd()
    }
    // The other half of this handle, over the first pixels of the page. It stays where it was taken until it is left.
    PanelWindow {
        id: rim
        property real held: -1
        visible: panel.visible && !root.covered && (!root.filled || held >= 0)
        screen: panel.screen
        anchors { left: true; top: true; bottom: true }
        margins.left: held >= 0 ? held : panel.width
        implicitWidth: 7
        exclusionMode: ExclusionMode.Ignore
        color: "transparent"
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta-divider"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        BarEdge { anchors.fill: parent; mark: -2.5; from: rim.margins.left; onPressedChanged: rim.held = pressed ? panel.width : -1 }
    }
    // ---- Dividers between panes, and the shield above Chrome ---------------------------
    readonly property var dividers: Logic.dividers(windows, turned)
    readonly property var screenOf: { const w = focused; return w && Quickshell.screens.find(s => w.at[0] >= s.x && w.at[0] < s.x + s.width && w.at[1] >= s.y && w.at[1] < s.y + s.height) || Quickshell.screens[0] }
    function resizePane(line, ratio) {
        if (line.key === "main") dispatch([shareCall(line.flip ? 1 - ratio : ratio)])
        else {
            // Relative steps from the last edge asked for, not from the last one read. The compositor counts them on the whole
            // width of the screen, the room of the bar included.
            const target = Math.round(line.from + ratio * line.size), was = heldEdges[line.key], scale = line.vertical && !roomRefused ? (line.size + panel.narrow) / line.size : 1
            const step = Math.round((target - line.at) * scale) - Math.round((was - line.at) * scale)
            dispatch(['hl.dsp.window.resize({' + (line.vertical ? "x=" + step + ",y=0" : "x=0,y=" + step) + ',relative=true,window="address:' + line.address + '"})'])
            heldEdges[line.key] = target
        }
    }
    // While dividers are held: [{line, ratio, label}], and the lines as they were when they were taken.
    property var held: []
    property var heldLines: []
    // The edge of the bar where it was taken, when it is pulled with them.
    property real heldBar: -1
    property var heldEdges: ({})
    readonly property var gripLines: held.length ? heldLines : dividers
    function linesTake(lines) { heldLines = dividers; heldEdges = {}; for (const l of lines) heldEdges[l.key] = l.at; held = lines.map(l => ({line: l, ratio: (l.at - l.from) / l.size, label: ""})) }
    function linesTo(x, y) {
        const next = held.map(h => { const l = h.line, s = Logic.snap((l.at + (l.vertical ? x : y) - l.from) / l.size, l.size); return {line: l, ratio: s.ratio, label: s.label} })
        const change = next.some((h, i) => h.ratio !== held[i].ratio)
        held = next
        if (change && !resizeRate.running) resizeRate.start()
    }
    function linesEnd() { if (!held.length) return; if (resizeRate.running) { resizeRate.stop(); for (const h of held) resizePane(h.line, h.ratio) } held = []; settled.restart() }
    // Where lines meet, those of the bar too: all of them are pulled at once, each its own way.
    readonly property var crossLines: {
        const s = screenOf, out = dividers.slice()
        if (!s || !panel.visible || covered || filled) return out
        if (expanded) out.push({key: "bar", vertical: true, at: s.x + panel.width, start: s.y, length: s.height})
        if (pull.visible && pull.spot) out.push({key: "stack", vertical: false, at: s.y + pull.spot.edge + 2, start: s.x, length: lowWide})
        return out
    }
    readonly property var crossings: Logic.crossings(crossLines, 10).filter(c => !frames.some(w => Logic.within(w, c.x, c.y, 10, headTall + 2)))
    property var crossHeld: null
    property var litLines: []
    // The compositor does not announce resizes: read the result.
    Timer { id: settled; property int left: 0; interval: 80; repeat: true; onRunningChanged: if (running) left = 4; onTriggered: { root.readWindows(); if (--left <= 0) stop() } }
    // Resizing real windows is limited to about 30 steps per second.
    Timer { id: resizeRate; interval: 33; onTriggered: { for (const h of root.held) root.resizePane(h.line, h.ratio) } }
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
                left: !line ? 0 : (vertical ? line.at - 6 : line.start) - screen.x
                top: !line ? 0 : (vertical ? line.start : line.at - 6) - screen.y
            }
            implicitWidth: !line || vertical ? 12 : line.length
            implicitHeight: line && vertical ? line.length : 12
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "vanta-divider"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            Sash {
                anchors.fill: parent
                vertical: grip.vertical
                lit: !!grip.line && root.litLines.includes(grip.line.key)
                property real taken: 0
                onPressed: mouse => { taken = grip.vertical ? mouse.x : mouse.y; root.linesTake([grip.line]) }
                onPositionChanged: mouse => { if (pressed) root.linesTo(mouse.x - taken, mouse.y - taken) }
                onReleased: root.linesEnd()
                onCanceled: root.linesEnd()
                // Double click: equal halves.
                onDoubleClicked: { const l = grip.line; root.held = []; if (l && l.key === "main") root.resizePane(l, .5); settled.restart() }
            }
        }
    }
    // The crossings, over the lines that meet there.
    Variants {
        model: [0, 1, 2, 3, 4, 5]
        PanelWindow {
            id: cross
            required property int modelData
            readonly property var spot: (root.crossHeld || root.crossings)[modelData] || null
            visible: !!spot
            screen: root.screenOf
            anchors { left: true; top: true }
            margins { left: spot ? spot.x - 11 - screen.x : 0; top: spot ? spot.y - 11 - screen.y : 0 }
            implicitWidth: 22; implicitHeight: 22
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "vanta-divider"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            MouseArea {
                id: knot
                property var start: null
                anchors.fill: parent; hoverEnabled: true; preventStealing: true; cursorShape: Qt.SizeAllCursor
                onContainsMouseChanged: root.litLines = containsMouse && cross.spot ? cross.spot.keys : []
                onPressed: mouse => {
                    const keys = cross.spot.keys, lines = root.dividers.filter(l => keys.includes(l.key))
                    start = {x: mouse.x, y: mouse.y, w: panel.width, bar: keys.includes("bar"), stack: keys.includes("stack")}
                    root.crossHeld = root.crossings; root.litLines = []
                    if (lines.length) root.linesTake(lines)
                    if (start.bar) { root.heldBar = panel.width; root.edgeTake() }
                    if (start.stack) root.stackTake()
                }
                onPositionChanged: mouse => {
                    if (!pressed || !start) return
                    const x = mouse.x - start.x, y = mouse.y - start.y
                    if (root.held.length) root.linesTo(x, y)
                    if (start.bar) root.edgeTo(start.w + x)
                    if (start.stack) root.stackTo(-y)
                }
                function end() { start = null; root.linesEnd(); root.edgeEnd(); root.stackEnd(); root.crossHeld = null; root.heldBar = -1 }
                onReleased: end()
                onCanceled: end()
            }
        }
    }
    PanelWindow {
        // The lines that are held and their fractions, click-through.
        id: guide
        readonly property var lines: Logic.guides(root.held, root.heldBar < 0 ? null : {was: screen.x + root.heldBar, now: screen.x + panel.width}, root.heldLines)
        visible: root.held.length > 0
        screen: root.screenOf
        anchors { left: true; right: true; top: true; bottom: true }
        exclusionMode: ExclusionMode.Ignore
        color: "transparent"
        mask: Region {}
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.namespace: "vanta-guide"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        Repeater {
            model: root.held.length
            delegate: Rectangle {
                required property int index
                readonly property var one: guide.lines[index] || null
                readonly property var line: one || {vertical: true, at: 0, start: 0, length: 0}
                readonly property real at: line.at
                color: one && one.label ? root.accent : "#d4d4d8"
                x: (line.vertical ? at - 1 : line.start) - guide.screen.x; y: (line.vertical ? line.start : at - 1) - guide.screen.y
                width: line.vertical ? 2 : line.length; height: line.vertical ? line.length : 2
                Rectangle {
                    visible: !!parent.one && parent.one.label !== ""
                    anchors.centerIn: parent; width: 40; height: 24; color: root.accent
                    Text { anchors.centerIn: parent; text: parent.parent.one ? parent.parent.one.label : ""; color: "#0b0b0e"; font { pixelSize: 13; weight: Font.Bold } }
                }
            }
        }
    }
    // Frame of a floating page: it is moved by it, resized by its corners, and a double click puts it back in the list. Its
    // head has its title and what makes it go: put away (a click in the list brings it back), a page like the others, closed.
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
            readonly property int rim: root.rimWide
            readonly property int head: root.headTall
            readonly property var item: win && root.all.find(i => i.address === win.address && i.hover) || null
            margins { left: box.x - rim - screen.x; top: box.y - head - screen.y }
            implicitWidth: box.w + rim * 2; implicitHeight: box.h + head + rim
            exclusionMode: ExclusionMode.Ignore
            color: "transparent"
            // The first pixels of the page are kept too: Chrome shows its "exit full screen" button when they are touched.
            mask: Region { width: frame.width; height: frame.height; Region { x: frame.rim; y: frame.head + 4; width: frame.box.w; height: frame.box.h - 4; intersection: Intersection.Subtract } }
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "vanta-float"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            readonly property bool lit: held || onFrame.hovered
            readonly property color ground: lit ? "#3a3a42" : "#1e1e24"
            Item { anchors.fill: parent; HoverHandler { id: onFrame } }
            Rectangle { width: parent.width; height: frame.head; color: frame.ground }
            Rectangle { y: parent.height - height; width: parent.width; height: frame.rim; color: frame.ground }
            Rectangle { width: frame.rim; height: parent.height; color: frame.ground }
            Rectangle { x: parent.width - width; width: frame.rim; height: parent.height; color: frame.ground }
            Rectangle { anchors.fill: parent; color: "transparent"; border { width: 1; color: frame.lit ? "#8b8b94" : "#3a3a42" } }
            component Edge: MouseArea {
                property string mode: "move"
                hoverEnabled: true; preventStealing: true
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
            Text {
                x: 12; width: ways.x - x - 6; height: frame.head; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText
                text: frame.item ? frame.item.title : frame.win ? frame.win.title || "" : ""; font.pixelSize: 13; color: frame.lit ? "#ffffff" : "#a5a5ae"
            }
            Row {
                id: ways
                x: parent.width - width - 14; height: frame.head
                Glyph { width: 32; height: parent.height; glyph: "minus"; idle: "#c4c4cc"; onClicked: frame.item ? root.hideFloat(frame.item) : root.putAway(frame.win.address) }
                Glyph { visible: !!frame.item && !frame.item.born; width: 32; height: parent.height; size: 14; glyph: "square"; idle: "#c4c4cc"; onClicked: root.floatBack(frame.item) }
                Glyph { width: 32; height: parent.height; glyph: "x"; idle: "#c4c4cc"; onClicked: frame.item ? root.close(frame.item) : root.dispatch(['hl.dsp.window.close({' + root.win(frame.win.address) + '})']) }
            }
        }
    }
    PanelWindow {
        // Where a row pulled out of the bar will float, click-through.
        id: landing
        readonly property var box: root.dragOut ? Logic.floatBox(root.beside, root.dragOut) : null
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
    // The empty window of Chrome that waits out of sight (extension/worker.js) is no page. Once a page has moved in it is one
    // like any other, and comes to the screen as if it had just been opened.
    // Chrome is told that it is full screen, so that it hides its own tabs; its window keeps its place.
    function stripCall(address) { return 'hl.dsp.window.fullscreen_state({internal=0,client=2,action="set",' + win(address) + '})' }
    function spareOut(list) {
        const idle = list.filter(w => Logic.isChrome(w) && w.title.startsWith("Vanta spare"))
        const seen = idle.filter(w => w.workspace.name !== "special:spare")
        if (seen.length) dispatch(seen.map(w => moveCall(w.address, '"special:spare"', false)))
        // Full screen long before it is needed: what Chrome says about it is said to nobody.
        const strip = idle.filter(w => w.fullscreenClient !== 2)
        if (strip.length) dispatch(strip.map(w => stripCall(w.address)))
        return idle.length ? list.filter(w => !idle.includes(w)) : list
    }
    function spareTaken() {
        const w = !detaching && windows.find(w => w.workspace.name === "special:spare")
        if (w) { dispatch([moveCall(w.address, '"emptynm"', true), stripCall(w.address), focusCall(w.address)]); wmDebounce.restart() }
    }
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

    // ---- What can be done with a tab: unfolds under it -----------------------------------
    // Opened by its button or a right click, left as soon as something is chosen or the pointer is elsewhere for a while.
    property string options: ""
    onOptionsChanged: if (options) inSight.restart()
    // "left", "right", "up" or "down" for the page that has this side for itself, "" for one that shares its part with others.
    function placeOf(i) {
        if (i.low || i.hover || i.view === null) return i.low ? "bar" : i.hover ? "float" : "alone"
        const side = Logic.sideOf(windows, i.view), w = Logic.sideHolder(windows, i.view), group = groupOf(i)
        // Two by two: the one at the top of its column has what this column gives.
        if (group.length > 3) return ["left", "right"][group.findIndex(o => o.key === i.key)] || ""
        return !side ? "" : w.address === i.address ? side : group.length > 2 ? "" : {left: "right", up: "down"}[side]
    }
    // Those it is shown with, or would be: its group, otherwise what is on the screen. None for the page that is there alone.
    function matesOf(i) { const b = i.view !== null && !i.low && !i.hover ? i : backItem(); return b ? groupOf(b).filter(o => o.key !== i.key) : [] }
    function otherSpaces(i) { return spaces.filter(s => s.id !== homeOf[i.key]) }
    function optionsTall(i) { return options === i.key ? rowHeight * ((flatRow(i) ? 3 : 5) + (otherSpaces(i).length ? 1 : 0)) : 0 }
    function putAt(i, where) {
        options = ""
        const now = placeOf(i), again = () => all.find(o => o.key === i.key)
        if (where === now) return where === "float" ? showFloat(i) : open(i)
        if (where === "float") return floatOut(i)
        if (where === "bar") return lowPut(i)
        if (where === "alone") return now === "bar" ? lowEnd(i) : now === "float" ? floatBack(i) : (separate(i), dispatch([focusCall(i.address)]))
        if (now === "bar") lowEnd(i, () => putAt(again(), where))
        else if (now === "float") floatBack(i, true, where)
        else if (i.view !== null) settle(i, where, .5)
        else settleBeside(matesOf(i)[0], i, where)
    }
    function askFor(i, what) {
        options = ""
        if (what === "pin") setPin(i, !i.locked)
        else if (what === "duplicate") send("duplicate_tab", {id: i.id})
        else if (what === "sleep") send("discard_tab", {id: i.id})
        else newSpace(i)
    }
    // ---- Menus of the other things ------------------------------------------------------
    function openMenu(item, source) { menuItem = item; menu.at = source.mapToItem(null, 0, 0).y; menu.visible = true }
    function menuActions(i) {
        if (!i) return []
        if (i.actions) return i.actions
        if (i.space) return [["Rename", () => renameSpace(i.space)], ["New space", () => newSpace(null)], ["Remove, keep its pages", () => removeSpace(i.space)]]
        return []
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
