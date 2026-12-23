import QtQuick

// Blocks side by side with the same line between them, all in whole pixels of the screen.
// One with a `share` takes its part of the room left, the others keep their `own` width or their natural one. `down` puts them under each other.
Item {
    id: cells
    property real share: 1
    property bool down: false
    // One surface, without lines inside.
    property bool joined: false
    readonly property real line: joined ? 0 : Px.gap
    readonly property var blocks: { const out = []; for (let i = 0; i < children.length; i++) if (!(children[i] instanceof Repeater) && children[i].visible && (children[i].share || children[i].own || children[i].implicitWidth > 0)) out.push(children[i]); return out }
    implicitHeight: { const all = blocks.map(b => Px.at(b.implicitHeight)); return down ? all.reduce((a, b) => a + b + cells.line, -cells.line) : Math.max.apply(null, all.concat([0])) }
    readonly property var plan: {
        if (down) { let y = 0; return blocks.map(b => { const h = Px.at(b.implicitHeight), p = {b: b, x: 0, y: y, w: width, h: h}; y += h + cells.line; return p }) }
        const d = Px.dpr, line = Math.round(cells.line * d), own = b => Math.round((b.own || b.implicitWidth) * d), shares = blocks.reduce((a, b) => a + (b.share || 0), 0)
        const left = Math.max(0, Math.floor(width * d + .01) - line * (blocks.length - 1) - blocks.reduce((a, b) => a + (b.share ? 0 : own(b)), 0))
        let x = 0, given = 0, used = 0
        return blocks.map(b => {
            let w = 0
            if (b.share) { given += b.share; w = Math.round(left * given / shares) - used; used += w } else w = own(b)
            const p = {b: b, x: x / d, y: 0, w: w / d, h: height}; x += w + line; return p
        })
    }
    onPlanChanged: { for (const p of plan) { p.b.x = p.x; p.b.y = p.y; p.b.width = p.w; p.b.height = p.h } }
}
