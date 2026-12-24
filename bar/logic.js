.pragma library
// Pure sidebar logic, tested with node (tests/logic.js).

// A page floating above the others carries this mark. Windows that float by themselves (passwords, file choices,
// sign-in pages, video) get it too, with a second one: they never belong to the list of tabs.
// The compositor gives the address of a closed window to the next one: not enough to tell them apart.
function identity(w) { return w.address + "/" + (w.stableId || w.initialClass || "") }
function hovering(w) { return (w.tags || []).some(t => /^hover\*?$/.test(t)) }
// Over the bar by hand: pinned only to be drawn above the pages of the bar, which are. The others that are pinned stay in
// front of every page.
function over(w) { return (w.tags || []).some(t => /^over\*?$/.test(t)) }
function fixed(w) { return !!w.pinned && !over(w) }
function born(w) { return (w.tags || []).some(t => /^born\*?$/.test(t)) }
// Windows without tabs are named after the extension that made them: ours are pages like the others.
let own = ""
function setOwn(id) { own = id || "" }
function small(w) { return own !== "" && (w.class || "").startsWith("chrome-" + own + "-") }
function isChrome(w) { return (/^(google-chrome|google-chrome-stable)$/i.test(w.class || "") || small(w)) && (!w.floating || hovering(w) || docked(w)) && !born(w) }
// Small windows opened by a page (sign-in, payment), as told by the extension.
function popups(told, clients, map) {
    const mapped = Object.keys(map).map(k => map[k])
    return clients.filter(c => isChrome(c) && !c.floating && c.mapped !== false && !mapped.includes(c.address) && (told || []).some(t => chromeTitle(c, t.title)))
}
// Floating windows without the mark yet. Menus of old applications are windows too: small, or without a name.
// A page put at the bottom of the bar: a window that stays on the screen, whatever the view.
function docked(c) { return !!c && (c.tags || []).some(t => t.replace(/\*$/, "") === "low") }
// Pages and terminals follow the width they are given. A game, a video player or a picture only gets smaller.
function bends(c) { return !!c && !c.xwayland && (isChrome(c) || /^foot(client)?$/i.test(c.class || "")) }
// Minutes and seconds, hours when there are some.
function clock(s) { s = Math.max(0, Math.floor(s || 0)); const two = n => String(n).padStart(2, "0"), h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60; return h ? h + ":" + two(m) + ":" + two(s % 60) : m + ":" + two(s % 60) }
// Where each row of the bar is: in one column, or in two that are filled from left to right, always the one with fewer rows.
// Pages shown together are one block, in one column. What a row unfolds (its choices, its controls) is under it and as wide
// as it is; it is not counted, so that unfolding never sends a row to the other column. The pages of the bar are as wide as
// the bar: each under its row, or under both rows when these share a line.
function blockOf(i) { return i.block && !i.low ? i.view : null }
function lines(items, two, width, row, gap, at, extra, page) {
    const rows = {}, half = at(width / 2), y = [0, 0], count = [0, 0]
    two = two && items.length > 1
    for (let n = 0; n < items.length;) {
        const c = two && count[1] < count[0] ? 1 : 0, block = blockOf(items[n])
        let more = true
        while (more) {
            const i = items[n++], r = rows[i.key] = {x: c ? half : 0, y: y[c], w: !two ? width : c ? width - half : half, cut: two && !c, second: false, extra: extra(i), fill: 0, page: 0, tall: 0}
            more = r.down = block !== null && n < items.length && blockOf(items[n]) === block
            y[c] += row + r.extra; count[c]++
            if (!two && page(i) > 0) { r.page = row + r.extra; r.tall = page(i); y[0] += r.tall }
        }
    }
    let end = Math.max(y[0], y[1])
    const open = two ? items.filter(i => page(i) > 0) : []
    if (open.length) for (const i of items) { const r = rows[i.key]; r.fill = end - r.y - row - r.extra }
    open.forEach((i, k) => {
        const r = rows[i.key]
        if (k) end += gap
        r.page = end - r.y; r.tall = page(i); r.second = k > 0; end += r.tall
    })
    return {rows: rows, height: end, count: Math.max(count[0], count[1])}
}
// The stack of the bar: its rows as in the list, then the one page that is shown, under them all. `top`: what separates it
// from the list. With two columns, a last row that is alone on its line takes all of it.
function stack(items, two, width, row, gap, at, extra, tall, top) {
    const lay = lines(items, two, width, row, gap, at, extra, () => 0), last = items.length ? lay.rows[items[items.length - 1].key] : null
    if (last && last.cut && last.y + row + last.extra >= lay.height && items.every(i => lay.rows[i.key] === last || lay.rows[i.key].y < last.y)) { last.w = width; last.cut = false }
    for (const k in lay.rows) lay.rows[k].y += top
    lay.page = top + lay.height; lay.tall = items.length ? tall : 0; lay.height = items.length ? lay.page + lay.tall : 0
    return lay
}
// The row under a point, and how far down it is in it.
function under(lay, items, width, row, x, y) {
    x = Math.max(0, Math.min(width - 1, x))
    for (let n = 0; n < items.length; n++) {
        const r = lay.rows[items[n].key]
        if (!r) continue
        if (y >= r.y && y < r.y + row + r.extra && x >= r.x && x < r.x + r.w) return {index: n, part: (y - r.y) / (row + r.extra)}
        if (r.tall && y >= r.y + r.page && y < r.y + r.page + r.tall) return {index: n, part: 1}
    }
    return null
}
// With two columns a row that is dropped takes the place under the pointer: which one, and before which row of the list.
function landing(items, key, width, row, at, extra, x, y) {
    const rest = items.filter(i => i.key !== key), half = at(width / 2), side = x >= half ? 1 : 0, top = [0, 0], count = [0, 0]
    let best = null
    const offer = index => {
        const c = count[1] < count[0] ? 1 : 0, far = (c === side ? 0 : 1e6) + Math.abs(top[c] + row / 2 - y)
        if (!best || far < best.far) best = {far: far, index: index, x: c ? half : 0, y: top[c], w: c ? width - half : half}
        return c
    }
    for (let n = 0; n < rest.length;) {
        const c = offer(items.indexOf(rest[n])), block = blockOf(rest[n])
        do { top[c] += row + extra(rest[n]); count[c]++; n++ } while (n < rest.length && block !== null && blockOf(rest[n]) === block)
    }
    offer(items.length)
    return best
}
// Heights of the pages of the bar, {key, want, least, kind}, in a room shared with the list. An ordinary page ("loose") gives
// way first, so that five lines of the list stay (four with two tabs on each); then a video or a game ("firm"), down to three lines (two), at the price of black
// around it; at last what was set by hand. Nothing goes under its `least`, except when there really is no room.
function heights(pages, room, rows, row, two) {
    const h = {}, sum = () => pages.reduce((s, p) => s + h[p.key], 0)
    for (const p of pages) h[p.key] = Math.max(p.want, p.least)
    const give = (kind, lines, least) => {
        for (let turn = 0; turn < 4; turn++) {
            const over = sum() - (room - Math.min(lines, rows) * row), able = pages.filter(p => (!kind || p.kind === kind) && h[p.key] > least(p) + .5)
            if (over < .5 || !able.length) return
            const total = able.reduce((s, p) => s + h[p.key], 0)
            for (const p of able) h[p.key] = Math.max(least(p), h[p.key] - over * h[p.key] / total)
        }
    }
    give("loose", two ? 4 : 5, p => Math.max(p.least, Math.min(p.want, 90)))
    give("firm", two ? 2 : 3, p => p.least)
    give("", 1, p => p.least)
    give("", 0, () => 0)
    return h
}
// Two on each line, the long ones alone.
function paired(list, long) { const out = []; let free = false; for (const v of list) { if (long(v)) { out.push([v]); free = false } else if (free) { out[out.length - 1].push(v); free = false } else { out.push([v]); free = true } } return out }
function arrivals(clients) { return clients.filter(c => c.floating && !hovering(c) && !docked(c) && c.mapped !== false && !c.hidden && c.size[0] >= 160 && c.size[1] >= 80 && !(c.xwayland && !c.title)) }

function toUrl(value) {
    const t = value.trim()
    if (!t) return "chrome://newtab/"
    if (/^(https?:\/\/|chrome:\/\/)/i.test(t)) return t
    if (/^(localhost|\d{1,3}(\.\d{1,3}){3})(:\d+)?(\/\S*)?$/i.test(t)) return "http://" + t
    return /^[^\s/]+\.[^\s/]+(?:\/\S*)?$/.test(t) ? "https://" + t : "https://www.google.com/search?q=" + encodeURIComponent(t)
}

function shortUrl(url) {
    const m = /^https?:\/\/(?:www\.)?([^/?#]+)/i.exec(url || "")
    return m ? m[1] : /^chrome:\/\/newtab/i.test(url || "") ? "" : url || ""
}

// The same page, for one asked by a program: the secret of VS Code (tkn) leaves the address once it is open. What must
// be opened in it (payload) is always asked again.
function samePage(open, asked) {
    const cut = u => { const m = /^(https?:\/\/[^/?#]+)\/*([^?#]*)\??([^#]*)/i.exec(u || ""); return m ? m[1].toLowerCase() + "/" + m[2] + "?" + m[3].split("&").filter(p => p && !/^tkn=/.test(p)).map(p => { try { return decodeURIComponent(p) } catch(e) { return p } }).sort().join("&") : "" }
    return !!cut(open) && !/[?&]payload=/.test(asked) && cut(open) === cut(asked)
}

function chromeTitle(w, title) { return !!title && (w.title === title || (w.title || "").startsWith(title + " - ")) }

// Which compositor window shows which Chrome window: by title, then by elimination.
// Known pairs are kept, because titles reach both sides at slightly different times.
function mapWindows(tabs, clients, previous) {
    const chrome = clients.filter(isChrome), map = {}, used = {}
    const ids = Array.from(new Set(tabs.map(t => t.windowId)))
    const take = (id, address) => { map[id] = address; used[address] = true }
    const titleOf = id => (tabs.find(t => t.windowId === id && t.paneActive) || {}).title
    for (const id of ids) {
        const w = chrome.find(c => c.address === (previous || {})[id])
        if (w && !used[w.address]) take(id, w.address)
    }
    for (const id of ids) {
        const title = titleOf(id)
        const matches = chrome.filter(c => chromeTitle(c, title))
        if (matches.length !== 1 || map[id] === matches[0].address) continue
        const holder = ids.find(o => map[o] === matches[0].address)
        // A wrong earlier guess gives way to an exact title.
        if (holder !== undefined) { if (chromeTitle(matches[0], titleOf(holder))) continue; delete map[holder] }
        if (map[id]) delete used[map[id]]
        take(id, matches[0].address)
    }
    // Several windows with the same title: the one Chrome calls active is the one that had the focus last.
    const now = tabs.find(t => t.active), last = focusedClient(chrome)
    if (now && !map[now.windowId] && last && !used[last.address] && chromeTitle(last, now.title)) take(now.windowId, last.address)
    const freeIds = ids.filter(id => !map[id]), free = chrome.filter(c => !used[c.address])
    if (freeIds.length === 1 && free.length === 1) take(freeIds[0], free[0].address)
    return map
}

function focusedClient(clients) {
    return clients.filter(c => c.mapped !== false && c.focusHistoryID >= 0).sort((a, b) => a.focusHistoryID - b.focusHistoryID)[0] || null
}

// ---- Places: a row keeps the number it was given, the places before it may be empty --------
function isGap(key) { return /^gap/.test(key) }
// The keys with enough empty places to have one at `index`.
function padded(keys, index, name) {
    const next = keys.slice()
    while (next.length <= index) next.push(name(next.length))
    return next
}
// `key` goes to an empty place and leaves one behind.
function swapped(keys, key, index) {
    const from = keys.indexOf(key), next = keys.slice()
    if (from < 0 || from === index || !isGap(keys[index] || "")) return keys
    next[from] = keys[index]; next[index] = key
    return next
}
// The empty places at the end that nobody is looking at.
function trailing(items, kept) {
    let n = items.length
    while (n && items[n - 1].kind === "gap" && items[n - 1].key !== kept) n--
    return items.slice(n).map(i => i.key)
}

// Sidebar rows. Tabs shown together with something else form one block, in the order of the list: the screen follows it.
function buildItems(tabs, clients, map, order) {
    const focused = focusedClient(clients), view = focused ? focused.workspace.id : null
    const byAddress = {}, panes = {}
    for (const c of clients) {
        byAddress[c.address] = c
        if (!c.floating) panes[c.workspace.id] = (panes[c.workspace.id] || 0) + 1
    }
    const natural = tabs.slice().sort((a, b) => a.windowId - b.windowId || a.index - b.index)
    const items = natural.map(t => {
        const w = byAddress[map[t.windowId]], shown = !!w && t.paneActive, hover = !!w && hovering(w)
        return {key: "t" + t.id, kind: "tab", id: t.id, windowId: t.windowId, address: w ? w.address : "", title: t.title || "New tab", url: t.url || "", icon: t.favIconUrl || "",
            audible: !!t.audible, muted: !!t.muted, sound: t.sound || null, discarded: !!t.discarded, paneActive: !!t.paneActive,
            x: w ? w.at[0] * 10000 + w.at[1] : 0,
            hover: hover, kept: hover && fixed(w),
            view: shown && !hover && panes[w.workspace.id] > 1 ? w.workspace.id : null,
            shown: shown && (w.workspace.id === view || (hover || docked(w)) && !!w.pinned), active: shown && !!focused && w.address === focused.address}
    })
    // Chrome popups are not normal browser windows; list them so they can be reached and closed.
    const mapped = Object.keys(map).map(k => map[k]), known = new Set(tabs.map(t => t.windowId)).size === mapped.length
    for (const c of clients) {
        if (isChrome(c) && (!known || mapped.includes(c.address) || !tabs.length)) continue
        items.push({key: "w" + c.address, kind: "window", address: c.address, app: c.class || "", title: c.title || c.class || "?", x: c.at[0] * 10000 + c.at[1],
            hover: hovering(c), born: born(c), kept: hovering(c) && fixed(c),
            view: !c.floating && panes[c.workspace.id] > 1 ? c.workspace.id : null,
            shown: c.workspace.id === view || (hovering(c) || docked(c)) && !!c.pinned, active: !!focused && c.address === focused.address})
    }
    // Places left empty on purpose.
    for (const k of order) if (isGap(k)) items.push({key: k, kind: "gap", address: "", title: "", app: "", x: 0, hover: false, kept: false, view: null, shown: false, active: false})
    const rank = {}
    order.forEach((k, i) => rank[k] = i)
    const sorted = items.map((it, i) => ({it: it, r: it.key in rank ? rank[it.key] : order.length + i})).sort((a, b) => a.r - b.r).map(e => e.it)
    const result = [], done = {}
    for (const it of sorted) {
        if (done[it.key]) continue
        const block = it.view === null ? [it] : sorted.filter(o => o.view === it.view)
        block.forEach((o, i) => { done[o.key] = true; o.block = block.length < 2 ? "" : i === 0 ? "first" : i === block.length - 1 ? "last" : "middle"; result.push(o) })
    }
    // Floating pages and the one at the bottom keep their row, with a small map of the screen (see `sketch`).
    return result
}

// The places a page can have, drawn: the parts of the screen as "x,y,w,h" from 0 to 1, its own one with a star. The bar is in
// every drawing, always as wide ("="): one sees what is left for the pages. What floats is in the middle of the screen, over
// the bar too. The four sides depend on who is there: see `sided`.
var shapes = {alone: "0,0,.2,1= .2,0,.8,1*", float: "0,0,.2,1= .2,0,.8,1 .14,.24,.72,.52*", bar: "0,0,.2,.4= .2,0,.8,1 0,.4,.2,.6*"}
// The rule of the pages shown together: one page takes a side of the screen, the others share the rest. From four on there are
// two columns, and a page only chooses its column. Drawn for `count` pages, this one included.
function sided(side, count) {
    const across = side === "up" || side === "down", parts = [], others = count - 1
    const put = (along, over, a, o, mine) => parts.push((across ? [.2 + over * .8, along, o * .8, a] : [.2 + along * .8, over, a * .8, o]).map(v => String(Math.round(v * 1000) / 1000)).join() + (mine ? "*" : ""))
    if (count > 3) {
        const left = Math.floor(count / 2), right = count - left
        for (let i = 0; i < left; i++) put(0, i / left, .5, 1 / left, side === "left" && !i)
        for (let i = 0; i < right; i++) put(.5, i / right, .5, 1 / right, side === "right" && !i)
    } else {
        const first = side === "left" || side === "up"
        put(first ? 0 : .5, 0, .5, 1, true)
        for (let i = 0; i < others; i++) put(first ? .5 : 0, i / others, .5, 1 / others, false)
    }
    return "0,0,.2,1= " + parts.join(" ")
}
// Where a row is on the screen, drawn the same way, for a page shown together with others, one that floats and the one
// at the bottom of the bar. Nothing for the rest.
// low: the pages shown in the bar, from top to bottom.
function sketch(item, clients) {
    if (item.low) return ""
    if (item.hover) return shapes.float
    if (item.view === null || item.view === undefined) return ""
    const panes = clients.filter(c => c.workspace.id === item.view && !c.floating && c.mapped !== false && c.size)
    if (panes.length < 2) return ""
    const x = Math.min.apply(null, panes.map(c => c.at[0])), y = Math.min.apply(null, panes.map(c => c.at[1]))
    const w = Math.max.apply(null, panes.map(c => c.at[0] + c.size[0])) - x, h = Math.max.apply(null, panes.map(c => c.at[1] + c.size[1])) - y
    const part = v => String(Math.round(v * 50) / 50)
    return "0,0,.2,1= " + panes.sort((a, b) => a.at[0] - b.at[0] || a.at[1] - b.at[1]).map(c => [.2 + (c.at[0] - x) / w * .8, (c.at[1] - y) / h, c.size[0] / w * .8, c.size[1] / h].map(part).join() + (c.address === item.address ? "*" : "")).join(" ")
}
// The same in whole points of a map of `w` by `h`, with `gap` between the parts.
function drawn(text, w, h, gap) {
    return text.split(" ").filter(Boolean).map(t => {
        const mine = t.endsWith("*"), v = t.replace(/[*=]/, "").split(",").map(Number)
        const x = Math.round(v[0] * (w + gap)), y = Math.round(v[1] * (h + gap))
        return {mine: mine, bar: t.endsWith("="), x: x, y: y, w: Math.max(1, Math.round((v[0] + v[2]) * (w + gap)) - gap - x), h: Math.max(1, Math.round((v[1] + v[3]) * (h + gap)) - gap - y)}
    })
}

function reading(a, b) { return a.at[1] - b.at[1] || a.at[0] - b.at[0] }
function panesOf(clients, view) { return clients.filter(c => c.workspace.id === view && !c.floating && c.mapped !== false && c.size).sort(reading) }
// Up to three pages together: the side of the one that has a side for itself ("left", "right", "up", "down"). Two pages are
// told from the first one. "" for a page alone, and for two columns.
function sideOf(clients, view) {
    const p = panesOf(clients, view)
    if (p.length < 2 || p.some(c => c.fullscreen > 0)) return ""
    const x = Math.min.apply(null, p.map(c => c.at[0])), y = p[0].at[1], w = Math.max.apply(null, p.map(c => c.at[0] + c.size[0])) - x, h = Math.max.apply(null, p.map(c => c.at[1] + c.size[1])) - y
    const last = p[p.length - 1], tall = p.filter(c => c.size[1] >= h - 2)
    if (p[0].size[0] >= w - 2) return "up"
    if (last.size[0] >= w - 2) return "down"
    return !tall.length ? "" : tall[0].at[0] <= x + 2 ? "left" : "right"
}
// Whose side it is.
function sideHolder(clients, view) {
    const p = panesOf(clients, view), side = sideOf(clients, view)
    return !side ? null : side === "down" ? p[p.length - 1] : side === "right" ? p.slice().sort((a, b) => b.at[0] - a.at[0])[0] : p[0]
}

// Pages shown together, in two parts: left and right, or above and under (stacked). Up to three pages, one of them has a part
// for itself (flip: the second part); from four on, two columns. change: how many must go to the left. turn: they are too many
// for the side they have. turned: the views whose first page is on the right or under the others; the places alone do not tell
// them from two columns that have just lost a page.
function columns(clients, turned) {
    const now = focusedClient(clients)
    return now ? columnsIn(clients, now.workspace.id, turned) : {view: null, left: [], right: [], change: 0}
}
function columnsIn(clients, view, turned) {
    const panes = clients.filter(c => c.workspace.id === view && !c.floating && c.mapped !== false).sort((a, b) => a.at[0] - b.at[0] || a.at[1] - b.at[1]), side = sideOf(clients, view), many = panes.length > 3, flip = (side === "right" || side === "down") && !!turned && !!turned[view]
    const done = (left, right, more) => Object.assign({view: view, left: left, right: right}, flip ? {flip: true} : {}, more)
    if (side === "up" || side === "down") {
        panes.sort(reading)
        const cut = side === "up" ? 1 : panes.length - 1
        return done(panes.slice(0, cut), panes.slice(cut), {change: many ? 1 : side === "down" && !flip ? 1 - cut : 0, stacked: true, turn: many})
    }
    const left = panes.filter(c => c.at[0] <= panes[0].at[0] + 2), right = panes.slice(left.length)
    if (flip) return done(left, right, {change: many ? 1 : 0, turn: many})
    return done(left, right, {change: panes.length < 2 ? 0 : Math.max(1, Math.floor(panes.length / 2)) - left.length})
}
// What gives a side of the view to a page, there already or on its way. way: side the compositor gives to its first page;
// swaps: exchanges that bring each page where it belongs; list: all of them in the order of the list, which is the one of the screen.
// Four pages are two by two: masters says how many more, or fewer, the first column takes, all in one go.
function giveSide(clients, view, address, side, turned) {
    const c = columnsIn(clients, view, turned), all = (c.flip ? c.right.concat(c.left) : c.left.concat(c.right)).map(w => w.address), rest = panesOf(clients, view).map(w => w.address).filter(a => a !== address)
    const first = side === "left" || side === "up", list = rest.slice(), swaps = []
    list.splice(first ? 0 : side === "right" ? 1 : rest.length, 0, address)
    // Two pages: always told from the first one, so that the share of the screen means the same thing.
    // Four: the compositor goes down the first column, then down the second one; the list goes from left to right, then down.
    const pair = list.length < 3, grid = list.length > 3, half = Math.floor(list.length / 2), have = all.includes(address) ? all : all.concat([address])
    const filled = c.flip ? 1 : c.left.length, masters = grid ? half - filled : 0
    // A column that grows takes the page in focus, which is this one, or the next one when it was already there.
    if (masters > 0) { const i = have.indexOf(address); have.splice(filled, 0, have.splice(i < filled ? filled : i, 1)[0]) }
    const want = pair ? list : !grid ? [address].concat(rest) : list.length > 4 ? have : [list[0], list[2], list[1], list[3]]
    want.forEach((a, i) => { if (have[i] === a) return; swaps.push([have[i], a]); have[have.indexOf(a)] = have[i]; have[i] = a })
    if (grid) return {way: "left", masters: masters, swaps: swaps, list: list}
    return {way: !pair ? side : side === "left" || side === "right" ? "left" : "up", swaps: swaps, list: list}
}

// The places on the screen, from left to right and from top to bottom, and the exchanges that put `wanted` (addresses,
// in the order of the list) in these places: [[address, address]].
function exchanges(clients, wanted, turned) {
    const c = columns(clients, turned), slots = c.left.concat(c.right).sort((a, b) => a.at[1] - b.at[1] || a.at[0] - b.at[0]).map(w => w.address), swaps = []
    if (slots.length < 2 || slots.length !== wanted.length || c.change || wanted.some(a => !slots.includes(a))) return []
    wanted.forEach((a, i) => { if (slots[i] === a) return; const at = slots.indexOf(a); swaps.push([slots[i], a]); slots[at] = slots[i]; slots[i] = a })
    return swaps
}

// The page on the left (by < 0) or on the right of this one; above or under it when nothing is on that side.
function sideways(clients, address, by) {
    const now = clients.find(c => c.address === address)
    if (!now) return null
    const panes = clients.filter(c => c !== now && c.workspace.id === now.workspace.id && !c.floating && c.mapped !== false)
    const next = k => {
        const o = 1 - k, shared = c => Math.min(c.at[o] + c.size[o], now.at[o] + now.size[o]) - Math.max(c.at[o], now.at[o])
        return panes.filter(c => shared(c) > 2 && (by < 0 ? c.at[k] + c.size[k] <= now.at[k] + 2 : c.at[k] >= now.at[k] + now.size[k] - 2)).sort((a, b) => shared(b) - shared(a))[0] || null
    }
    return next(0) || (/^(up|down)$/.test(sideOf(clients, now.workspace.id)) ? next(1) : null)
}

// A video that plays out of sight, alone in its window: Chrome believes it is seen and goes on drawing it. Behind the
// page of another window it only keeps its sound. {id, windowId}: which one, and behind whom; null when there is none.
function tuckable(items, tabs) {
    const free = i => i.kind === "tab" && i.view === null && !i.low && !i.hover && !i.locked, count = id => tabs.filter(t => t.windowId === id).length
    const page = items.find(i => free(i) && !i.shown && i.paneActive && i.sound && i.sound.video && i.sound.playing && count(i.windowId) === 1)
    const other = page && items.find(i => free(i) && i.paneActive && i.windowId !== page.windowId)
    return other ? {id: page.id, windowId: other.windowId} : null
}

// Lines between panes shown together: one between the two columns (or under the page above), one between the panes of a column.
function dividers(clients, turned) {
    const now = focusedClient(clients)
    if (!now || clients.some(c => c.workspace.id === now.workspace.id && c.fullscreen > 0)) return []
    const c = columns(clients, turned)
    if (!c.right.length) return []
    if (c.stacked) {
        const top = c.left[0], last = c.right[c.right.length - 1], x = top.at[0], width = last.at[0] + last.size[0] - x, lines = []
        for (const row of [c.left, c.right]) row.slice(0, -1).forEach(p => lines.push({key: p.address, vertical: true, at: p.at[0] + p.size[0], from: x, size: width, start: p.at[1], length: p.size[1], address: p.address}))
        return [Object.assign({key: "main", vertical: false, at: top.at[1] + top.size[1], from: top.at[1], size: last.at[1] + last.size[1] - top.at[1], start: x, length: width}, c.flip ? {flip: true} : {})].concat(lines)
    }
    const main = c.left[0], edge = main.at[0] + main.size[0], end = list => { const last = list[list.length - 1]; return last.at[1] + last.size[1] }
    if (c.right.some(p => p.at[0] < edge - 2)) return []
    const lines = [{key: "main", vertical: true, at: edge, from: main.at[0], size: Math.max.apply(null, c.right.map(p => p.at[0] + p.size[0])) - main.at[0], start: main.at[1], length: end(c.left) - main.at[1]}]
    if (c.flip) lines[0].flip = true
    for (const list of [c.left, c.right]) list.slice(0, -1).forEach(p => lines.push({key: p.address, vertical: false, at: p.at[1] + p.size[1], from: list[0].at[1], size: end(list) - list[0].at[1], start: p.at[0], length: p.size[0], address: p.address, top: p.at[1]}))
    return lines
}

// The lines that are held, as they are drawn: where each one is now, and its ends on the lines it touched, which move too.
// edge: the one of the bar when it is pulled with them, {was, now}; all the lines that stand then keep their share of what is left.
function guides(held, edge, lines) {
    const at = (l, ratio) => { const from = edge && l.vertical && Math.abs(l.from - edge.was) <= 10 ? edge.now : l.from; return from + ratio * (l.from + l.size - from) }
    const moved = held.map(h => ({vertical: h.line.vertical, was: h.line.at, now: at(h.line, h.ratio)})).concat(!edge ? [] : [{vertical: true, was: edge.was, now: edge.now}],
        !edge ? [] : (lines || []).filter(l => l.vertical && !held.some(h => h.line.key === l.key)).map(l => ({vertical: true, was: l.at, now: at(l, (l.at - l.from) / l.size)})))
    return held.map(h => {
        const l = h.line, end = v => { const m = moved.find(m => m.vertical !== l.vertical && Math.abs(m.was - v) <= 10); return m ? m.now : v }, start = end(l.start)
        return {vertical: l.vertical, at: at(l, h.ratio), start: start, length: Math.max(0, end(l.start + l.length) - start), label: h.label}
    })
}

// Where lines meet, three or four areas around: [{x, y, keys}]. Lines that cross another one at nearly the same place are one crossing.
function crossings(lines, reach) {
    const out = [], along = (l, v) => v >= l.start - reach && v <= l.start + l.length + reach
    for (const v of lines.filter(l => l.vertical)) for (const h of lines.filter(l => !l.vertical)) {
        if (!along(v, h.at) || !along(h, v.at)) continue
        const near = out.find(c => Math.abs(c.x - v.at) <= reach && Math.abs(c.y - h.at) <= reach)
        if (near) { for (const k of [v.key, h.key]) if (!near.keys.includes(k)) near.keys.push(k) }
        else out.push({x: v.at, y: h.at, keys: [v.key, h.key]})
    }
    return out
}
// Pull a divider to the obvious fractions when it comes within 22 px of one.
function snap(ratio, size) {
    const value = Math.max(.1, Math.min(.9, ratio))
    for (const f of [[1, 4], [1, 3], [1, 2], [2, 3], [3, 4]]) if (Math.abs(value - f[0] / f[1]) * size <= 22) return {ratio: f[0] / f[1], label: f[0] + "/" + f[1]}
    return {ratio: value, label: ""}
}

function moved(keys, key, index) {
    const from = keys.indexOf(key)
    if (from < 0) return keys
    const next = keys.slice()
    next.splice(from, 1)
    next.splice(from < index ? index - 1 : index, 0, key)
    return next
}

// These rows together and in this order, where the first of them that stays (not `arriving`) was.
function gathered(keys, group, arriving) {
    const from = group.map(k => k === arriving && group.length > 1 ? -1 : keys.indexOf(k)).filter(n => n >= 0), start = from.length ? Math.min.apply(null, from) : keys.length
    const before = keys.slice(0, start).filter(k => !group.includes(k))
    return before.concat(group, keys.filter(k => !group.includes(k) && !before.includes(k)))
}

// Position of a tab among the tabs of its own Chrome window, following the sidebar order.
function tabIndex(items, keys, item) {
    const same = {}
    items.forEach(i => { if (i.kind === "tab" && i.windowId === item.windowId) same[i.key] = true })
    return keys.filter(k => same[k]).indexOf(item.key)
}

// ---- "Open": one list for applications, open pages, addresses and searches ----------
function plainText(t) { return (t || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "") }

// Most used first; before any use, the usual applications of the system, then by name.
function byUse(apps, used, usual) {
    const rank = a => { const i = usual.indexOf(a.id); return i < 0 ? usual.length : i }
    return apps.slice().sort((a, b) => (used[b.id] || 0) - (used[a.id] || 0) || rank(a) - rank(b) || a.name.localeCompare(b.name))
}

// Rows for what is typed. The first one is what Enter does. `apps` is already in order of use.
// Commands of the bar never come first: they must be chosen on purpose.
// `files` are {name, path, place, project}: a project whose name starts with the query may come first.
// web: {sites, pages} already visited (history.py) and hints, what Google proposes for these letters.
// The first row is what Enter does; `rest` is what the field shows after the typed letters.
function choices(query, items, apps, actions, files, web) {
    const row = a => ({key: "a" + a.id, kind: "app", text: a.name, app: a})
    const file = f => ({key: "f" + f.path, kind: "file", text: f.name, file: f})
    const q = plainText(query.trim())
    if (!q) return [{key: "new", kind: "new", text: "New tab"}].concat(web && web.talk ? [{key: "talk", kind: "talk", text: web.talk, value: "Claude"}] : [], apps.map(row))
    const total = sum(query)
    if (total !== null) return [{key: "sum", kind: "sum", text: "= " + total, value: total}, {key: "web", kind: "web", text: "Search “" + query.trim() + "”", url: toUrl(query)}]
    const address = toUrl(query), search = address.startsWith("https://www.google.com/search?q=")
    const starts = a => q.length > 1 && plainText(a.name).split(/[\s-]+/).some((w, i, all) => all.slice(i).join(" ").startsWith(q))
    const found = apps.filter(a => plainText(a.name + " " + (a.generic || "")).includes(q))
    const best = search ? found.filter(starts) : []
    const paths = (files || []).filter(f => plainText(f.name).includes(q)), first = search && q.length > 2 ? paths.filter(f => f.project && plainText(f.name).startsWith(q)) : []
    const known = visited(q, web), site = known.site, typed = query.trim()
    const open = items.filter(i => plainText(i.title + " " + (i.url || "")).includes(q)).map(i => ({key: i.key, kind: "open", text: i.title, item: i}))
    // Already open: go there rather than loading it once more.
    const there = site ? open.filter(o => o.item.kind === "tab" && shortUrl(o.item.url) === site.host).slice(0, 1) : []
    // A question mark, before or after, is for Claude; otherwise it comes second.
    const ask = web && web.ask && {key: "ask", kind: "ask", text: "Ask Claude", question: typed.replace(/^\?\s*/, "")}
    if (ask && typed.startsWith("?")) return ask.question ? [ask] : []
    const main = {key: "web", kind: "web", search: search, text: search ? "Search “" + typed + "”" : "Go to " + typed, url: address}
    const hints = !search ? [] : ((web || {}).hints || []).filter(h => plainText(h.text) !== q).slice(0, 5).map(h => ({key: "s" + h.text, kind: "web", search: !h.url, text: h.text, url: h.url || "https://www.google.com/search?q=" + encodeURIComponent(h.text)}))
    // The whole name of a command: that command, before any search.
    const named = q.length < 4 ? [] : (actions || []).filter(a => plainText(a.text) === q)
    return named.map(a => ({key: "c" + a.id, kind: "action", text: a.text, action: a})).concat(best.map(row), first.map(file))
        .concat(there, site ? [site] : [], ask && search && /\S\s*\?$/.test(typed) ? [ask, main] : ask && search && q.length > 2 ? [main, ask] : [main])
        .concat(q.length < 2 ? [] : (actions || []).filter(a => !named.includes(a)).filter(a => plainText(a.text + " " + a.words).split(/[\s-]+/).some(w => w.startsWith(q)) || plainText(a.text).startsWith(q)).map(a => ({key: "c" + a.id, kind: "action", text: a.text, action: a})))
        .concat(open.filter(o => !there.includes(o)))
        .concat(hints, known.pages)
        .concat(found.filter(a => !best.includes(a)).map(row))
        .concat(paths.filter(f => !first.includes(f)).map(file))
}

// Best site for these letters, then the pages that contain every word.
function visited(q, web) {
    if (!web || !q) return {site: null, pages: []}
    let site = null, best = 0
    const bare = q.replace(/^https?:\/\/(www\.)?|^www\./, "")
    if (bare && !/\s/.test(bare)) for (const [host, url, title, score] of web.sites || []) {
        if (host === bare) { site = null; best = Infinity; break }
        // The address itself, then one of its words (web.whatsapp.com), then its title.
        const way = host.startsWith(bare) ? 4 : bare.length < 2 ? 0 : host.split(".").slice(0, -1).some(w => w.startsWith(bare)) ? 2 : plainText(title).startsWith(bare) && score > 6 ? .8 : 0
        if (way * score <= best || way && score < 2) continue
        best = way * score
        site = {key: "h" + url, kind: "web", site: true, host: host, text: title || host, url: url, value: title ? host : "", rest: way === 4 ? host.slice(bare.length) : ""}
    }
    const words = q.split(/\s+/), pages = [], seen = {}
    // An address being typed goes on with its path.
    const path = /\//.test(bare) ? (web.pages || []).find(p => p[0].replace(/^https?:\/\/(www\.)?/, "").toLowerCase().startsWith(bare) && p[2] >= 2) : null
    if (path) { const short = path[0].replace(/^https?:\/\/(www\.)?/, ""); if (short.length > bare.length) site = {key: "h" + path[0], kind: "web", site: true, host: shortUrl(path[0]), text: path[1] || short, url: path[0], value: "", rest: short.slice(bare.length)} }
    if (q.length > 1) for (const [url, title, score, plain] of web.pages || []) {
        if (pages.length >= 6) break
        const name = title || url
        if (seen[name] || site && site.url === url || !words.every(w => plain.includes(w))) continue
        seen[name] = true; pages.push({key: "h" + url, kind: "web", text: name, url: url, value: shortUrl(url)})
    }
    return {site: site, pages: pages}
}

// Answer of Google's completion service: ["letters", ["proposal", …], …, {"google:suggesttype": ["QUERY", "NAVIGATION", …]}]
function hints(text) {
    try {
        const a = JSON.parse(text), more = a[4] || {}, types = more["google:suggesttype"] || []
        return a[1].map((t, i) => types[i] === "NAVIGATION" ? {text: shortUrl(t), url: /^https?:\/\//.test(t) ? t : ""} : {text: t, url: ""}).filter(h => h.text && h.text.length < 120)
    } catch(e) { return [] }
}

function clipRows(query, clips) {
    const q = plainText(query.trim())
    const rows = clips.filter(c => !q || plainText(c.text).includes(q)).map(c => ({key: c.id, kind: "clip", text: c.text, clip: c}))
    return rows
}

// ---- Keyboard --------------------------------------------------------------------------
// Row reached from `key` by going `by` rows down (or up), around the ends.
function neighbour(items, key, by) {
    const at = items.findIndex(i => i.key === key)
    if (!items.length) return null
    return items[at < 0 ? 0 : (at + by + items.length) % items.length]
}

// Order after moving a row one place, together with the rows shown beside it.
function shifted(items, key, by) {
    const keys = items.map(i => i.key), at = keys.indexOf(key)
    if (at < 0) return keys
    const same = i => i === at || items[at].view !== null && items[i].view === items[at].view
    let first = at, last = at
    while (first > 0 && same(first - 1)) first--
    while (last < keys.length - 1 && same(last + 1)) last++
    const other = by < 0 ? first - 1 : last + 1
    if (other < 0 || other >= keys.length) return keys
    // The neighbour may be a side-by-side block as well: pass all of it.
    let from = other, to = other
    const beside = i => items[other].view !== null && items[i].view === items[other].view
    while (from > 0 && beside(from - 1)) from--
    while (to < keys.length - 1 && beside(to + 1)) to++
    const block = keys.slice(first, last + 1), passed = keys.slice(from, to + 1)
    return by < 0 ? keys.slice(0, from).concat(block, passed, keys.slice(last + 1)) : keys.slice(0, first).concat(passed, block, keys.slice(to + 1))
}

// Next usual size of the left pane.
function nextRatio(ratio, by) {
    const all = [1 / 4, 1 / 3, 1 / 2, 2 / 3, 3 / 4]
    return by > 0 ? all.find(r => r > ratio + .01) || all[4] : all.slice().reverse().find(r => r < ratio - .01) || all[0]
}

// Shortcuts that carry a description in hyprland.lua, as lines for the help page.
function shortcuts(binds) {
    const names = {Left: "←", Right: "→", Up: "↑", Down: "↓", Return: "Enter", space: "Space", parenright: ")", equal: "=", agrave: "à", Print: "PrtSc", Super_L: ""}
    const digits = {10: "1", 11: "2", 12: "3", 13: "4", 14: "5", 15: "6", 16: "7", 17: "8", 18: "9", 19: "à", 20: ")", 21: "="}
    const lines = []
    for (const b of binds) {
        if (!b.description) continue
        const name = b.keycode ? digits[b.keycode] || "" : b.key in names ? names[b.key] : b.key
        const mods = [[64, "Super"], [4, "Ctrl"], [8, "Alt"], [1, "Shift"]].filter(m => b.modmask & m[0]).map(m => m[1]).join(" ")
        const line = lines.find(l => l.text === b.description)
        if (!line) lines.push({text: b.description, mods: mods, keys: [name]})
        else if (line.mods === mods) line.keys.push(name)
    }
    return lines.map(l => ({text: l.text, keys: (l.mods + " " + (l.keys.length > 2 ? l.keys[0] + "…" + l.keys[l.keys.length - 1] : l.keys.join(" "))).trim()}))
}

// ---- Sums typed in the field. Nothing is executed: numbers, + - * / ^ % and brackets are read here.
function sum(text) {
    const s = text.trim().replace(/^=/, "").replace(/×/g, "*").replace(/÷/g, "/").replace(/(\d|\))\s*x\s*(?=[\d(])/gi, "$1*").replace(/(\d),(?=\d)/g, "$1.")
    // Dates, telephone numbers and addresses are not sums.
    if (!/^[-+*\/^%().\d\s]+$/.test(s) || /^\s*\d{2,4}([-\/])\d{1,2}\1\d{2,4}\s*$/.test(s) || /\d\s+\d/.test(s) || !/[\d)%]\s*[-+*\/^%(]/.test(s)) return null
    const parts = s.match(/\d+(\.\d+)?|\.\d+|[-+*\/^%()]/g)
    if (!parts || parts.join("") !== s.replace(/\s/g, "")) return null
    let i = 0, ok = true
    function level() {
        let left = product().value
        while (parts[i] === "+" || parts[i] === "-") {
            const minus = parts[i++] === "-", right = product(), value = right.percent ? left * right.value : right.value
            left = minus ? left - value : left + value
        }
        return left
    }
    // "200 + 15 %" adds 15 % of 200; elsewhere "15 %" is 0.15.
    function product() {
        const first = signed()
        let value = first.value, alone = true
        while (parts[i] === "*" || parts[i] === "/" || parts[i] === "(") {
            const divide = parts[i] === "/"
            if (parts[i] !== "(") i++
            const next = signed().value
            value = divide ? value / next : value * next; alone = false
        }
        return {value: value, percent: alone && first.percent}
    }
    function signed() { if (parts[i] === "-") { i++; const r = signed(); return {value: -r.value, percent: r.percent} } if (parts[i] === "+") i++; return power() }
    function power() { const base = atom(); if (parts[i] !== "^") return base; i++; return {value: Math.pow(base.value, signed().value), percent: false} }
    function atom() {
        let value = 0
        if (parts[i] === "(") { i++; value = level(); if (parts[i++] !== ")") ok = false }
        else if (/\d/.test(parts[i] || "")) value = parseFloat(parts[i++])
        else ok = false
        let percent = false
        while (ok && parts[i] === "%") { i++; value /= 100; percent = true }
        return {value: value, percent: percent}
    }
    const value = level()
    return ok && i === parts.length && isFinite(value) ? String(parseFloat(value.toPrecision(12))) : null
}

// ---- Memory of the rows: their space, order and views survive a restart of the bar, of Chrome or
// of the computer. Finds which open rows are the remembered ones; `known` rows are left alone.
function recall(rows, items, known) {
    const left = rows.slice(), found = {}
    const same = (r, i) => r.kind === i.kind && (i.kind === "tab" ? r.url === i.url : r.app === i.app)
    const look = test => { for (const i of items) if (!known[i.key] && !found[i.key]) { const at = left.findIndex(r => same(r, i) && test(r, i)); if (at >= 0) found[i.key] = left.splice(at, 1)[0] } }
    look((r, i) => r.key === i.key)
    look(() => true)
    return {left: left, found: found}
}

// What is kept of the open rows. Windows that float by themselves do not come back.
function snapshot(items, homes, clients) {
    const byAddress = {}
    for (const c of clients) byAddress[c.address] = c
    return items.filter(i => i.kind === "tab" ? i.url && i.url.length < 4096 : byAddress[i.address] && !i.born && (i.hover || i.low || !byAddress[i.address].floating)).map((i, n) => {
        const r = {key: i.key, kind: i.kind, n: n, home: homes[i.key] || ""}
        if (i.kind === "tab") r.url = i.url; else r.app = i.app
        if (i.locked) r.pin = true
        if (i.low) r.low = i.low
        if (i.low && i.front) r.front = true
        if (i.lowWide) r.lowWide = i.lowWide
        if (i.deck) r.deck = true
        const own = byAddress[i.address]
        if (i.hover && own) { r.hover = own.at.concat(own.size); if (i.kept) r.kept = true }
        if (i.view === null) return r
        // Together with others: the first one also remembers how the width is shared.
        r.view = i.view
        const panes = clients.filter(c => c.workspace.id === i.view && !c.floating).sort((a, b) => a.at[0] - b.at[0]), side = sideOf(clients, i.view)
        if (side && side !== "left") r.side = side
        if (side === "up" || side === "down") {
            panes.sort((a, b) => a.at[1] - b.at[1])
            const last = panes[panes.length - 1]
            if (i.block === "first") r.ratio = Math.round(panes[0].size[1] / (last.at[1] + last.size[1] - panes[0].at[1]) * 10000) / 10000
            return r
        }
        const width = panes.length < 2 ? 0 : Math.max.apply(null, panes.map(c => c.at[0] + c.size[0])) - panes[0].at[0]
        if (width > 0 && i.block === "first") r.ratio = Math.round(panes[0].size[0] / width * 10000) / 10000
        return r
    })
}

// Views to build again: pairs to put together, left to right.
function joins(placed) {
    const views = {}, pairs = []
    for (const key of Object.keys(placed)) if (placed[key].view !== undefined) (views[placed[key].view] = views[placed[key].view] || []).push({key: key, n: placed[key].n, ratio: placed[key].ratio, side: placed[key].side || (placed[key].stack ? "up" : "left")})
    for (const v of Object.keys(views)) {
        const list = views[v].sort((a, b) => a.n - b.n)
        for (let i = 1; i < list.length; i++) pairs.push({left: list[i - 1].key, right: list[i].key, side: list[0].side === "up" ? "up" : "left"})
        // Then the way of the whole view: which page has a side for itself, and how the screen is shared.
        const side = list[0].side, holder = side === "right" ? 1 : side === "down" ? list.length - 1 : 0
        if (list.length > 1) pairs.push({holder: list[holder].key, side: side, ratio: list[0].ratio})
    }
    return pairs
}

// Where a floating page goes: half of the room, in the middle or under the pointer, always reachable.
function floatBox(area, at, box) {
    const w = Math.min(area.w - 24, box ? box[2] : Math.max(520, Math.round(area.w * .5))), h = Math.min(area.h - 36, box ? box[3] : Math.round(area.h * .62))
    const x = box ? box[0] : at ? at.x - w / 2 : area.x + (area.w - w) / 2, y = box ? box[1] : at ? at.y + 6 : area.y + (area.h - h) / 2
    return keepInside(area, Math.round(x), Math.round(y), w, h)
}
// All of it inside an area, made smaller when it is larger than that.
function keepInside(area, x, y, w, h) {
    w = Math.min(w, area.w); h = Math.min(h, area.h)
    return {x: Math.max(area.x, Math.min(area.x + area.w - w, x)), y: Math.max(area.y, Math.min(area.y + area.h - h, y)), w: w, h: h}
}

// Where a floating window that is badly placed goes; nothing when it is well placed. It stays in `area`, the room beside
// the bar; one that had put itself in the middle of the whole screen (`mid`) goes to the middle of that room.
// screen: for one that was put over the bar by hand, the whole screen.
function aside(area, mid, at, size, screen) {
    const w = Math.min(size[0], area.w), centred = Math.abs(at[0] + size[0] / 2 - mid) < 3
    const b = screen ? keepInside(screen, at[0], at[1], size[0], size[1]) : keepInside(area, at[0] < area.x && centred ? Math.round(area.x + (area.w - w) / 2) : at[0], at[1], size[0], size[1])
    return b.x === at[0] && b.y === at[1] && b.w === size[0] && b.h === size[1] ? null : b
}

// ---- Battery -------------------------------------------------------------------------
// One warning for each step down, forgotten once plugged in.
function batteryStep(charge, unplugged, warned) {
    if (!unplugged) return {warned: 100, step: 0}
    const step = [3, 5, 15].find(s => charge <= s) || 0
    return step && step < warned ? {warned: step, step: step} : {warned: warned, step: 0}
}
function duration(seconds) {
    const m = Math.round(seconds / 60)
    return m < 1 ? "" : m < 60 ? m + " min" : Math.floor(m / 60) + " h" + (m % 60 ? " " + (m % 60 < 10 ? "0" : "") + m % 60 : "")
}
// "charging", "held" (plugged in, nothing left to charge) or "battery".
function batteryState(unplugged, status) { return unplugged ? "battery" : status === "Charging" ? "charging" : "held" }

// ---- Levels --------------------------------------------------------------------------
// Next step up or down from any value: 7 goes to 10 or 5, and 5 goes down to the lowest value.
function stepped(value, by, step) { return by > 0 ? Math.floor(value / step + 1e-6) * step + step : Math.ceil(value / step - 1e-6) * step - step }

// A date that fits: its last words go first, the time always stays.
// The time as it is, the rest of the date in a quieter colour.
function timed(text, quiet) {
    const safe = t => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/ {2}/g, "&nbsp; ")
    return text.split(/(\d{1,2}:\d{2}(?::\d{2})?(?:\s?[ap]\.?m\.?(?![a-z]))?)/i).map((t, i) => !t ? "" : i % 2 ? safe(t) : '<font color="' + quiet + '">' + safe(t) + "</font>").join("")
}
function shorter(text, room, measure) {
    const words = text.split(/(\s+)/), time = w => /\d:\d|^[ap]\.?m\.?$/i.test(w)
    const out = () => words.join("").replace(/[\s·|,\/–—-]+$/, "").replace(/^[\s·|,\/–—-]+/, "")
    while (measure(out()) > room) {
        const at = words.map((w, i) => /\S/.test(w) && !time(w) ? i : -1).filter(i => i >= 0).pop()
        if (at === undefined) break
        words.splice(at > 0 ? at - 1 : 0, 2)
    }
    return out()
}

// How long ago, in one short word.
function ago(ms) {
    const m = Math.floor(ms / 60000)
    return m < 1 ? "now" : m < 60 ? m + "m" : m < 1440 ? Math.floor(m / 60) + "h" : Math.floor(m / 1440) + "d"
}

// A floating page pulled by one of its corners ("lt", "rt", "lb", "rb"): the opposite corner stays.
function stretched(area, g, corner, dx, dy) {
    const left = corner.includes("l"), top = corner.includes("t"), right = g.x + g.w, bottom = g.y + g.h
    const w = Math.max(260, left ? Math.min(g.w - dx, right - area.x) : Math.min(g.w + dx, area.x + area.w - g.x)), h = Math.max(140, top ? Math.min(g.h - dy, bottom - area.y) : Math.min(g.h + dy, area.y + area.h - g.y))
    return {x: left ? right - w : g.x, y: top ? bottom - h : g.y, w: w, h: h}
}
function within(c, x, y, margin, head) { return x >= c.at[0] - margin && y >= c.at[1] - (head || margin) && x < c.at[0] + c.size[0] + margin && y < c.at[1] + c.size[1] + margin }

// ---- Sound of each application -------------------------------------------------------
function letters(text) { return plainText(text || "").replace(/[^a-z0-9]+/g, " ").trim() }
// "Google Chrome" and "Chrome google-chrome org.mpris.MediaPlayer2.chromium.instance12" are the same one.
function sameApp(stream, player) {
    const a = letters(stream).split(" ").filter(w => w.length > 2 && !/^(google|mozilla|the|media|player|audio|stream|playback|exe)$/.test(w)), b = letters(player)
    return a.some(w => b.includes(w))
}
// What each row plays: {rows: {key: {player, nodes}}, rest: what plays without a row of its own}. The pages of Chrome
// have their own players, told by the extension; the sound of Chrome as a whole is only their last resort.
function playing(items, players, streams, clients) {
    const names = n => { const p = n.properties || {}; return [n.name, p["application.name"], p["application.process.binary"]].filter(Boolean).join(" ") }
    const browser = n => { const b = (n.properties || {})["application.process.binary"]; return /^(google-)?chrom/i.test(b || n.name || "") }
    const chrome = streams.filter(browser), own = streams.filter(n => !browser(n)), rows = {}, rest = [], pid = {}, used = []
    for (const c of clients) pid[c.address] = c.pid
    for (const i of items) {
        if (i.kind === "tab" && (i.audible || i.muted || i.sound)) rows[i.key] = {player: null, nodes: chrome}
        if (i.kind !== "window") continue
        const nodes = own.filter(n => pid[i.address] > 1 && Number((n.properties || {})["application.process.id"]) === pid[i.address] || sameApp(names(n), i.app))
        if (nodes.length) { rows[i.key] = {player: null, nodes: nodes}; used.push.apply(used, nodes) }
    }
    for (const p of players) {
        if (/playerctld/.test(p.dbusName)) continue
        const title = p.trackTitle || "", web = /chrom/i.test([p.desktopEntry, p.identity].join(" ")), loud = items.filter(i => i.kind === "tab" && i.audible), name = (p.desktopEntry || p.identity || "?").toLowerCase()
        const row = web ? items.find(i => i.kind === "tab" && title && i.title.includes(title)) || (loud.length === 1 ? loud[0] : null) : items.find(i => i.kind === "window" && i.app.toLowerCase().includes(name))
        if (row) rows[row.key] = {player: p, nodes: rows[row.key] ? rows[row.key].nodes : web ? chrome : []}
        else if (!web) { const nodes = own.filter(n => !used.includes(n) && sameApp(names(n), [p.identity, p.desktopEntry, p.dbusName].join(" "))); used.push.apply(used, nodes); rest.push({key: p.dbusName || p.identity, name: p.identity, player: p, nodes: nodes}) }
    }
    const found = {}
    for (const n of own) {
        if (used.includes(n)) continue
        const p = n.properties || {}, name = p["application.name"] || n.description || n.nickname || n.name || "?"
        if (!found[name]) rest.push(found[name] = {key: name, name: name, player: null, nodes: []})
        found[name].nodes.push(n)
    }
    return {rows: rows, rest: rest}
}

// ---- Claude: one line of JSON for each event --------------------------------------------
function heard(talk, line) {
    let e
    try { e = JSON.parse(line) } catch(x) { return talk }
    const turns = talk.turns.slice(), last = Object.assign({}, turns[turns.length - 1]), next = Object.assign({}, talk)
    const ev = e.type === "stream_event" ? e.event || {} : {}
    if (e.session_id) next.id = e.session_id
    if (ev.type === "content_block_start" && /tool_use/.test((ev.content_block || {}).type)) { next.doing = "Searching the web…"; last.answer = "" }
    else if (ev.type === "content_block_delta" && (ev.delta || {}).type === "text_delta") last.answer += ev.delta.text
    else if (e.type === "result") { next.busy = false; next.failed = !!e.is_error; if (typeof e.result === "string" && e.result) last.answer = e.result; else if (!last.answer) last.answer = "No answer." }
    else if (!e.session_id) return talk
    turns[turns.length - 1] = last; next.turns = turns
    return next
}
