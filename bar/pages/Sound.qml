import QtQuick
import Quickshell.Services.Pipewire
import Quickshell
import "../parts"

// Sound: where it goes, and the microphone. What plays has its controls under its own row; here only what has no row.
Stack {
    id: page
    signal typing(bool on)
    signal back()
    signal closed()
    property bool sub: false
    property var rest: []
    readonly property var outputs: Pipewire.nodes.values.filter(n => n.isSink && !n.isStream && n.type !== undefined && n.audio)
    readonly property var inputs: Pipewire.nodes.values.filter(n => !n.isSink && !n.isStream && n.audio && !/\.monitor$/.test(n.name))
    readonly property var mic: Pipewire.defaultAudioSource
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property bool silent: !!sink && !!sink.audio && sink.audio.muted
    PwObjectTracker { objects: [page.mic, page.sink].filter(Boolean) }
    function label(n) { return (n.nickname && n.description && n.description.length > 34 ? n.nickname : n.description || n.nickname || n.name).replace(/^Built-in Audio /, "Built-in ") }
    Head {
        text: "Sound"; sub: page.sub; onBack: page.back(); onClosed: page.closed()
        Tool { visible: !!page.sink; width: Px.at(32); height: Px.at(32); glyph: page.silent ? "volume-x" : "volume-2"; on: page.silent; onClicked: page.sink.audio.muted = !page.sink.audio.muted }
    }
    Repeater {
        model: ScriptModel { values: page.rest; objectProp: "key" }
        delegate: Stack {
            id: app
            required property var modelData
            Caption { text: app.modelData.name }
            Rectangle { implicitHeight: controls.implicitHeight; height: implicitHeight; color: "#1c1c21"; Deck { id: controls; width: parent.width; player: app.modelData.player; nodes: app.modelData.nodes } }
        }
    }
    Caption { visible: page.outputs.length > 0; text: "Goes to" }
    Repeater { model: page.outputs; delegate: Line { required property var modelData; glyph: /bluez|headphone|headset/i.test(modelData.name) ? "headphones" : /hdmi|displayport/i.test(modelData.name) ? "picture-in-picture-2" : "volume-2"; text: page.label(modelData); on: modelData === Pipewire.defaultAudioSink; onClicked: Pipewire.preferredDefaultAudioSink = modelData } }
    Caption { visible: !!page.mic; text: "Microphone" }
    Level {
        readonly property var audio: page.mic ? page.mic.audio : null
        visible: !!audio
        glyph: audio && audio.muted ? "mic-off" : "mic"; off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
        onTyping: on => page.typing(on)
        onTapped: audio.muted = !audio.muted
        onPicked: v => { audio.muted = false; audio.volume = v / 100 }
    }
    Repeater { model: page.inputs.length > 1 ? page.inputs : []; delegate: Line { required property var modelData; glyph: "mic"; text: page.label(modelData); on: modelData === page.mic; onClicked: Pipewire.preferredDefaultAudioSource = modelData } }
}
