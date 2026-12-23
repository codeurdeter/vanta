import QtQuick
import Quickshell
import Quickshell.Services.Mpris
import Quickshell.Services.Pipewire
import "logic.js" as Logic

// What is playing, browsers first: its name, its three buttons with the moment it is at, then its own volume.
// Only while it plays and two minutes after a pause.
Stack {
    id: media
    signal opened(var player)
    signal typing(bool on)
    // A player whose own page is in sight at the bottom of the bar has its controls there.
    property var inSight: player => false
    // Its page in Chrome, with the volume of its own player when the extension knows it; and how to change it.
    property var tabOf: player => null
    signal sounded(int tab, var volume, var mute)
    readonly property var playing: Mpris.players.values.filter(p => p.isPlaying)
    property var last: null
    function browser(p) { return /chrom|firefox|mozilla/i.test(p.desktopEntry + p.identity + p.dbusName) }
    readonly property var shown: (playing.length ? playing : Mpris.players.values.filter(p => p === last)).filter(p => !inSight(p)).sort((a, b) => browser(b) - browser(a)).slice(0, 3)
    onPlayingChanged: { if (playing.length) { last = playing[0]; rest.stop() } else rest.restart() }
    Timer { id: rest; interval: 120000; onTriggered: media.last = null }
    readonly property var streams: shown.length ? Pipewire.nodes.values.filter(n => n.isStream && n.isSink && n.audio) : []
    PwObjectTracker { objects: media.streams }
    Repeater {
        model: ScriptModel { values: media.shown }
        delegate: Stack {
            id: line
            required property var modelData
            readonly property var nodes: media.streams.filter(n => Logic.sameApp(n.name, [modelData.identity, modelData.desktopEntry, modelData.dbusName].join(" ")))
            readonly property var audio: nodes.length ? nodes[0].audio : null
            readonly property bool web: media.browser(modelData)
            readonly property var tab: web ? media.tabOf(modelData) : null
            readonly property int page: tab ? tab.id : -1
            readonly property var sound: tab && tab.sound || null
            // Asked once for each page; the extension then tells every change made in the page.
            onPageChanged: if (page >= 0) media.sounded(page, null, null)
            Component.onCompleted: if (page >= 0) media.sounded(page, null, null)
            // A live stream has no end: nothing to move along.
            readonly property bool timed: modelData.positionSupported && modelData.lengthSupported && modelData.length > 0 && modelData.length < 360000
            Timer { interval: 1000; repeat: true; running: line.timed && line.modelData.isPlaying && media.visible; onTriggered: line.modelData.positionChanged() }
            Line {
                ground: "#1c1c21"
                text: [line.modelData.trackTitle || line.modelData.identity, line.modelData.trackArtist].filter(Boolean).join(" · ")
                onClicked: media.opened(line.modelData)
            }
            Cells {
                Tool { readonly property real share: line.timed ? 0 : 1; enabled: line.modelData.canGoPrevious; size: 13; glyph: "\uf048"; onClicked: line.modelData.previous() }
                Tool { readonly property real share: line.timed ? 0 : 1; glyph: line.modelData.isPlaying ? "\uf04c" : "\uf04b"; idle: "#ffffff"; onClicked: line.modelData.togglePlaying() }
                Tool { readonly property real share: line.timed ? 0 : 1; enabled: line.modelData.canGoNext; size: 13; glyph: "\uf051"; onClicked: line.modelData.next() }
                Level {
                    visible: line.timed; from: 0; to: Math.max(1, line.modelData.length); step: 1; fixed: !line.modelData.canSeek
                    value: line.timed ? line.modelData.position : 0; label: Logic.clock(shown) + " / " + Logic.clock(to)
                    onSettled: v => line.modelData.position = v
                }
            }
            // The volume of the video itself, the same slider as in its page or its player. Without one, the volume of
            // the program.
            Level {
                readonly property bool own: !line.web && line.modelData.volumeSupported && line.modelData.canControl
                visible: !!line.sound || own || !!line.audio; from: 0
                glyph: "\uf001"; off: line.sound ? line.sound.muted : !own && !!line.audio && line.audio.muted
                value: line.sound ? line.sound.volume : own ? line.modelData.volume * 100 : line.audio ? line.audio.volume * 100 : 0
                onTyping: on => media.typing(on)
                onTapped: if (line.sound) media.sounded(line.page, null, !line.sound.muted); else if (line.audio) { const m = !line.audio.muted; line.nodes.forEach(n => n.audio.muted = m) }
                onPicked: v => { if (line.sound) media.sounded(line.page, Math.round(v), null); else if (own) line.modelData.volume = v / 100; else line.nodes.forEach(n => { n.audio.muted = false; n.audio.volume = v / 100 }) }
            }
        }
    }
}
