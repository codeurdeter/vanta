import QtQuick
import QtQuick.Layouts
import Quickshell.Services.Pipewire

// Where the sound goes, and the microphone.
ColumnLayout {
    id: page
    signal typing(bool on)
    Layout.fillWidth: true; spacing: 0
    readonly property var outputs: Pipewire.nodes.values.filter(n => n.isSink && !n.isStream && n.type !== undefined && n.audio)
    readonly property var inputs: Pipewire.nodes.values.filter(n => !n.isSink && !n.isStream && n.audio && !/\.monitor$/.test(n.name))
    readonly property var mic: Pipewire.defaultAudioSource
    PwObjectTracker { objects: page.mic ? [page.mic] : [] }
    function label(n) { return (n.nickname && n.description && n.description.length > 34 ? n.nickname : n.description || n.nickname || n.name).replace(/^Built-in Audio /, "Built-in ") }
    Caption { visible: page.outputs.length > 0; text: "Sound goes to" }
    Repeater { model: page.outputs; delegate: Line { required property var modelData; Layout.fillWidth: true; implicitHeight: 24; glyph: /bluez|headphone|headset/i.test(modelData.name) ? "\uf025" : /hdmi|displayport/i.test(modelData.name) ? "\uf26c" : "\uf028"; text: page.label(modelData); on: modelData === Pipewire.defaultAudioSink; onClicked: Pipewire.preferredDefaultAudioSink = modelData } }
    Caption { visible: !!page.mic; text: "Microphone" }
    Level {
        readonly property var audio: page.mic ? page.mic.audio : null
        visible: !!audio; Layout.fillWidth: true; implicitHeight: 20
        glyph: audio && audio.muted ? "\uf131" : "\uf130"; off: !!audio && audio.muted; value: audio ? audio.volume * 100 : 0
        onTyping: on => page.typing(on)
        onTapped: audio.muted = !audio.muted
        onPicked: v => { audio.muted = false; audio.volume = v / 100 }
    }
    Repeater { model: page.inputs.length > 1 ? page.inputs : []; delegate: Line { required property var modelData; Layout.fillWidth: true; implicitHeight: 24; glyph: "\uf130"; text: page.label(modelData); on: modelData === page.mic; onClicked: Pipewire.preferredDefaultAudioSource = modelData } }
}
