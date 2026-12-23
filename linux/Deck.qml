import QtQuick
import "logic.js" as Logic

// What a row plays, right under it: its buttons with the moment it is at, then its volume. A program that only makes
// sound has the volume alone.
Stack {
    id: deck
    // The player told by the system, the sound of the program, and the player of the page itself, told by the
    // extension: {volume, muted, playing, time, duration, rate, at, steps}.
    property var player: null
    property var nodes: []
    property var sound: null
    // A page of Chrome, and whether the whole page is silent.
    property bool tab: false
    property bool muted: false
    property bool buttons: inPage || !!player
    property bool strip: !!sound || byPlayer || !!audio
    signal told(var what)
    signal silenced()
    signal typing(bool on)
    readonly property var audio: nodes.length ? nodes[0].audio : null
    readonly property bool inPage: !!sound && sound.playing !== undefined
    readonly property bool going: inPage ? sound.playing : !!player && player.isPlaying
    readonly property bool byPlayer: !tab && !!player && player.volumeSupported && player.canControl
    // A live stream has no end: nothing to move along.
    readonly property real length: inPage ? sound.duration || 0 : !!player && player.positionSupported && player.lengthSupported && player.length < 360000 ? Math.max(0, player.length) : 0
    property real now: 0
    readonly property real place: length <= 0 ? 0 : inPage ? Math.min(length, sound.time + (going ? Math.max(0, now - sound.at) / 1000 * (sound.rate || 1) : 0)) : player ? player.position : 0
    onSoundChanged: now = Date.now()
    Timer { interval: 1000; repeat: true; running: deck.going && deck.length > 0 && deck.visible; onTriggered: { deck.now = Date.now(); if (!deck.inPage) deck.player.positionChanged() } }
    Cells {
        visible: deck.buttons
        Tool { readonly property real share: deck.length > 0 ? 0 : 1; implicitWidth: 36; enabled: deck.player ? deck.player.canGoPrevious : deck.inPage && !!deck.sound.steps; size: 13; glyph: "\uf048"; onClicked: deck.player ? deck.player.previous() : deck.told({step: -1}) }
        Tool { readonly property real share: deck.length > 0 ? 0 : 1; implicitWidth: 36; enabled: deck.inPage || !!deck.player && deck.player.canTogglePlaying; glyph: deck.going ? "\uf04c" : "\uf04b"; idle: "#ffffff"; onClicked: deck.inPage ? deck.told({play: !deck.going}) : deck.player.togglePlaying() }
        Tool { readonly property real share: deck.length > 0 ? 0 : 1; implicitWidth: 36; enabled: deck.player ? deck.player.canGoNext : deck.inPage && !!deck.sound.steps; size: 13; glyph: "\uf051"; onClicked: deck.player ? deck.player.next() : deck.told({step: 1}) }
        Level {
            visible: deck.length > 0; from: 0; to: Math.max(1, deck.length); step: 1; fixed: !deck.inPage && !(deck.player && deck.player.canSeek)
            value: deck.place; label: Logic.clock(shown) + " / " + Logic.clock(to)
            onSettled: v => deck.inPage ? deck.told({time: v}) : deck.player.position = v
        }
    }
    // The volume of the video itself, the same slider as in its page. Without one, the volume of the program.
    Level {
        visible: deck.strip; from: 0
        off: deck.muted || (deck.sound ? deck.sound.muted : !deck.tab && !deck.byPlayer && !!deck.audio && deck.audio.muted)
        glyph: off ? "\uf6a9" : "\uf028"
        value: deck.sound ? deck.sound.volume : deck.byPlayer ? deck.player.volume * 100 : deck.audio ? deck.audio.volume * 100 : 0
        onTyping: on => deck.typing(on)
        onTapped: if (deck.muted || deck.tab && !deck.sound) deck.silenced(); else if (deck.sound) deck.told({mute: !deck.sound.muted}); else if (deck.audio) { const m = !deck.audio.muted; deck.nodes.forEach(n => n.audio.muted = m) }
        onPicked: v => { if (deck.sound) deck.told({volume: Math.round(v)}); else if (deck.byPlayer) deck.player.volume = v / 100; else deck.nodes.forEach(n => { n.audio.muted = false; n.audio.volume = v / 100 }) }
    }
}
