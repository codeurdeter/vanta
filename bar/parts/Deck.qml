import QtQuick
import "../logic.js" as Logic

// What a row plays, right under it, in the same block: a line with its buttons and its volume, and a line with the moment
// it is at when it has an end. A program that only makes sound has the volume alone. Quiet while its row is behind.
Column {
    id: deck
    // The player told by the system, the sound of the program, and the player of the page itself, told by the
    // extension: {volume, muted, playing, time, duration, rate, at, steps}.
    property var player: null
    property var nodes: []
    property var sound: null
    // A page of Chrome, and whether the whole page is silent.
    property bool tab: false
    property bool muted: false
    // Height of a line: that of a row, the black line under it included, so that what is beside it in the other column stays level with it (owner).
    property real line: 32
    // Everything on one line.
    property bool flat: false
    property color ink: "#a5a5ae"
    property bool buttons: inPage || !!player
    property bool strip: !!sound || byPlayer || !!audio
    signal told(var what)
    signal silenced()
    readonly property var audio: nodes.length ? nodes[0].audio : null
    readonly property bool inPage: !!sound && sound.playing !== undefined
    readonly property bool going: inPage ? sound.playing : !!player && player.isPlaying
    readonly property bool byPlayer: !tab && !!player && player.volumeSupported && player.canControl
    // A live stream has no end: nothing to move along.
    readonly property real length: inPage ? sound.duration || 0 : !!player && player.positionSupported && player.lengthSupported && player.length < 360000 ? Math.max(0, player.length) : 0
    property real now: 0
    readonly property real place: length <= 0 ? 0 : inPage && sound ? Math.min(length, sound.time + (going ? Math.max(0, now - sound.at) / 1000 * (sound.rate || 1) : 0)) : player ? player.position : 0
    onSoundChanged: now = Date.now()
    Timer { interval: 1000; repeat: true; running: deck.going && deck.length > 0 && deck.visible; onTriggered: { deck.now = Date.now(); if (!deck.inPage && deck.player) deck.player.positionChanged() } }
    function move(by) { const to = Math.max(0, Math.min(length - 1, place + by)); if (inPage) told({time: to}); else player.position = to }
    readonly property bool movable: length > 0 && (inPage || !!player && player.canSeek)
    readonly property int step: width < 300 ? 26 : 31
    component Key: Tool { bare: true; size: 16; idle: deck.ink; implicitWidth: deck.step }
    component Moment: Track {
        readonly property real share: 2
        ink: deck.ink; to: Math.max(1, deck.length); notch: 10; fixed: !deck.movable; value: deck.place
        onSettled: v => deck.inPage ? deck.told({time: v}) : deck.player.position = v
    }
    component Stamp: Text {
        property var of
        leftPadding: 10; rightPadding: 10; verticalAlignment: Text.AlignVCenter; text: Logic.clock(of.shown) + " / " + Logic.clock(of.to); color: of.awake ? "#ffffff" : deck.ink; font { pixelSize: 11; features: ({tnum: 1}) }
    }
    // The volume is the one of the video itself, the same slider as in its page. Without one, the volume of the program.
    Cells {
        width: parent.width; height: deck.line - (moment.visible ? 0 : Px.gap)
        Key { visible: deck.buttons; enabled: deck.player ? deck.player.canGoPrevious : deck.inPage && !!deck.sound.steps; glyph: "skip-back"; onClicked: deck.player ? deck.player.previous() : deck.told({step: -1}) }
        Key { visible: deck.buttons; enabled: deck.inPage || !!deck.player && deck.player.canTogglePlaying; size: 18; glyph: deck.going ? "pause" : "play"; onClicked: deck.inPage ? deck.told({play: !deck.going}) : deck.player.togglePlaying() }
        Key { visible: deck.buttons; enabled: deck.player ? deck.player.canGoNext : deck.inPage && !!deck.sound.steps; glyph: "skip-forward"; onClicked: deck.player ? deck.player.next() : deck.told({step: 1}) }
        Key { visible: deck.movable; word: "\u221210"; onClicked: deck.move(-10) }
        Key { visible: deck.movable; word: "+30"; onClicked: deck.move(30) }
        Item { visible: beside.visible; implicitWidth: 8; implicitHeight: 1 }
        Moment { id: beside; visible: deck.flat && deck.length > 0 }
        Stamp { visible: beside.visible; of: beside }
        Key { visible: deck.strip; size: 16; glyph: volume.off ? "volume-x" : "volume-2"; onClicked: if (deck.muted || deck.tab && !deck.sound) deck.silenced(); else if (deck.sound) deck.told({mute: !deck.sound.muted}); else if (deck.audio) { const m = !deck.audio.muted; deck.nodes.forEach(n => n.audio.muted = m) } }
        Track {
            id: volume
            readonly property real share: 1
            visible: deck.strip; ink: deck.ink
            off: deck.muted || (deck.sound ? deck.sound.muted : !deck.tab && !deck.byPlayer && !!deck.audio && deck.audio.muted)
            value: deck.sound ? deck.sound.volume : deck.byPlayer ? deck.player.volume * 100 : deck.audio ? deck.audio.volume * 100 : 0
            onPicked: v => { if (deck.sound) deck.told({volume: Math.round(v)}); else if (deck.byPlayer) deck.player.volume = v / 100; else deck.nodes.forEach(n => { n.audio.muted = false; n.audio.volume = v / 100 }) }
        }
        Text { visible: deck.strip; readonly property real own: 36; horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter; rightPadding: 10; text: Math.round(volume.shown); color: volume.awake ? "#ffffff" : volume.off ? "#4a4a53" : deck.ink; font { pixelSize: 11; features: ({tnum: 1}) } }
    }
    // The moment it is at, alone on its line when there is no room beside the buttons.
    Cells {
        id: moment
        visible: !deck.flat && deck.length > 0; width: parent.width; height: deck.line - Px.gap
        Item { implicitWidth: 12; implicitHeight: 1 }
        Moment { id: under; implicitHeight: 22 }
        Stamp { of: under }
    }
}
