import QtQuick
import Quickshell.Wayland

// A live picture of a window that waits out of sight, as wide as the bar. The window only draws while this
// looks at it. `part` (0 to 1 on each side) shows a piece of it alone.
MouseArea {
    id: mirror
    // The window, as the compositor describes it.
    property var client: null
    property var part: null
    // A page fills the width and starts at its top; the rest is always seen whole, in the middle.
    property bool whole: false
    readonly property var frame: part || {x: 0, y: 0, w: 1, h: 1}
    readonly property string address: client ? client.address : ""
    // Found by its name, then kept whatever its name becomes. (Quickshell also knows windows by address, but that
    // part of it can stop the whole bar when it starts.)
    property var source: null
    onAddressChanged: { source = null; find() }
    onVisibleChanged: if (visible) find()
    readonly property var same: !client ? [] : ToplevelManager.toplevels.values.filter(t => t.appId === client.class && t.title === client.title)
    readonly property bool lost: !source || !ToplevelManager.toplevels.values.includes(source)
    // Several with the same name: the right one has the right size.
    readonly property bool wrong: !!client && same.length > 1 && picture.hasContent && Math.abs(picture.sourceSize.width / Px.dpr - client.size[0]) > 4
    function find() { if (visible && same.length && (lost || wrong)) source = same[(same.indexOf(source) + 1) % same.length] }
    readonly property real fill: picture.sourceSize.width > 0 ? width / (picture.sourceSize.width * frame.w) : 0
    readonly property real zoom: whole && picture.sourceSize.height > 0 ? Math.min(fill, height / (picture.sourceSize.height * frame.h)) : fill
    clip: true
    Rectangle { anchors.fill: parent; color: "#000000" }
    // A first take can fail without a word.
    Timer { interval: 400; repeat: true; running: mirror.visible && !!mirror.client && (mirror.lost || mirror.wrong || !picture.hasContent); onTriggered: { mirror.find(); if (!picture.hasContent) again.restart() } }
    Timer { id: again; interval: 100 }
    ScreencopyView {
        id: picture
        live: true
        captureSource: mirror.visible && !mirror.lost && !again.running ? mirror.source : null
        // The picture stops when the window changes size while it is being taken: started again right after.
        onStopped: again.restart()
        // Taken at its real size, then reduced in halves: thin lines and small letters stay readable.
        width: sourceSize.width / Px.dpr; height: sourceSize.height / Px.dpr
        layer { enabled: true; smooth: true; mipmap: true }
        transformOrigin: Item.TopLeft; scale: mirror.zoom * Px.dpr
        readonly property real wide: sourceSize.width * mirror.zoom
        readonly property real tall: sourceSize.height * mirror.zoom
        x: Px.at((mirror.width - mirror.frame.w * wide) / 2 - mirror.frame.x * wide)
        y: Px.at((mirror.whole ? (mirror.height - mirror.frame.h * tall) / 2 : 0) - mirror.frame.y * tall)
    }
}
