import QtQuick
import Quickshell.Services.Pipewire
import "logic.js" as Logic

// Sound: each application on its own, where it goes, and the microphone. The bar of the whole sound stays below.
Stack {
    id: page
    signal typing(bool on)
    signal back()
    signal closed()
    property bool sub: false
    readonly property var outputs: Pipewire.nodes.values.filter(n => n.isSink && !n.isStream && n.type !== undefined && n.audio)
    readonly property var inputs: Pipewire.nodes.values.filter(n => !n.isSink && !n.isStream && n.audio && !/\.monitor$/.test(n.name))
    readonly property var streams: Pipewire.nodes.values.filter(n => n.isStream && n.isSink && n.audio)
    readonly property var mic: Pipewire.defaultAudioSource
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property bool silent: !!sink && !!sink.audio && sink.audio.muted
    PwObjectTracker { objects: page.streams.concat(page.mic ? [page.mic] : [], page.sink ? [page.sink] : []) }
    function label(n) { return (n.nickname && n.description && n.description.length > 34 ? n.nickname : n.description || n.nickname || n.name).replace(/^Built-in Audio /, "Built-in ") }
    Head {
        text: "Sound"; sub: page.sub; onBack: page.back(); onClosed: page.closed()
        Tool { visible: !!page.sink; width: Px.at(32); height: Px.at(32); glyph: page.silent ? "\uf6a9" : "\uf028"; on: page.silent; onClicked: page.sink.audio.muted = !page.sink.audio.muted }
    }
    Repeater {
        model: Logic.byApp(page.streams)
        delegate: Stack {
            id: app
            required property var modelData
            readonly property var audio: modelData.nodes[0].audio
            Caption { text: app.modelData.name }
            Level {
                from: 0
                glyph: app.audio && app.audio.muted ? "\uf6a9" : "\uf028"; off: !!app.audio && app.audio.muted; value: app.audio ? app.audio.volume * 100 : 0
                onTyping: on => page.typing(on)
                onTapped: { const m = !app.audio.muted; app.modelData.nodes.forEach(n => n.audio.muted = m) }
                onPicked: v => app.modelData.nodes.forEach(n => { n.audio.muted = false; n.audio.volume = v / 100 })
            }
        }
    }
    Caption { visible: page.outputs.length > 0; text: "Goes to" }
    Repeater { model: page.outputs; delegate: Line { required property var modelData; glyph: /bluez|headphone|headset/i.test(modelData.name) ? "\uf025" : /hdmi|displayport/i.test(modelData.name) ? "\uf26c" : "\uf028"; text: page.label(modelData); on: modelData === Pipewire.defaultAudioSink; onClicked: Pipewire.preferredDefaultAudioSink = modelData } }
    Caption { visible: !!page.mic; text: "Microphone" }
    Level {
        readonly property var audio: page.mic ? page.mic.audio : null
        visible: !!audio
        glyph: audio && audio.muted ? "\uf131" : "\uf130"; off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
        onTyping: on => page.typing(on)
        onTapped: audio.muted = !audio.muted
        onPicked: v => { audio.muted = false; audio.volume = v / 100 }
    }
    Repeater { model: page.inputs.length > 1 ? page.inputs : []; delegate: Line { required property var modelData; glyph: "\uf130"; text: page.label(modelData); on: modelData === page.mic; onClicked: Pipewire.preferredDefaultAudioSource = modelData } }
}
