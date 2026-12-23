import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Bluetooth
import "../parts"

// Bluetooth page: one click connects, disconnects or pairs.
Stack {
    id: page
    property bool sub: false
    property real room: 500
    signal back()
    signal closed()
    signal menu(var actions, var source)
    signal advanced()
    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property bool powered: !!adapter && adapter.enabled
    // Devices that never gave a name are beacons and neighbours: not worth a row.
    readonly property var list: !powered ? [] : adapter.devices.values.filter(d => d.paired || d.deviceName && !/^([0-9A-F]{2}[-:]){5}/i.test(d.deviceName)).sort((a, b) => b.connected - a.connected || b.paired - a.paired || a.name.localeCompare(b.name))
    property string pairing: ""
    property string problem: ""
    onPoweredChanged: if (powered) adapter.discovering = true
    Component.onCompleted: if (powered) adapter.discovering = true
    Component.onDestruction: if (powered && adapter.discovering) adapter.discovering = false
    Process {
        id: pair
        property var device: null
        onExited: { const d = device; page.pairing = ""; if (d && d.paired) { d.trusted = true; d.connect() } else page.problem = "Not paired. Is it in pairing mode?" }
    }
    function pick(d) {
        problem = ""
        if (d.connected) d.disconnect()
        else if (d.paired) d.connect()
        else if (!pair.running) { pairing = d.address; pair.device = d; pair.command = ["bluetoothctl", "--agent", "NoInputNoOutput", "--timeout", "25", "pair", d.address]; pair.running = true }
    }
    Head {
        text: page.adapter ? "Bluetooth" : "No Bluetooth"; value: page.powered && page.adapter.discovering ? "searching…" : ""; sub: page.sub; onBack: page.back(); onClosed: page.closed()
        Tool { width: Px.at(32); height: Px.at(32); visible: !!page.adapter; glyph: "power"; on: page.powered; onClicked: page.adapter.enabled = !page.adapter.enabled }
    }
    ListView {
        height: Px.at(Math.min(224, page.room - y - 30)); spacing: Px.gap
        clip: true; boundsBehavior: Flickable.StopAtBounds
        model: ScriptModel { values: page.list }
        delegate: Line {
            id: line
            required property var modelData
            readonly property bool busy: page.pairing === modelData.address || modelData.state === BluetoothDeviceState.Connecting || modelData.state === BluetoothDeviceState.Disconnecting
            width: ListView.view.width; height: Px.at(28); acceptedButtons: Qt.LeftButton | Qt.RightButton
            glyph: /headset|headphone|audio/.test(modelData.icon) ? "headphones" : /mouse/.test(modelData.icon) ? "mouse" : /keyboard/.test(modelData.icon) ? "keyboard" : /phone/.test(modelData.icon) ? "smartphone" : /gaming/.test(modelData.icon) ? "gamepad-2" : "circle"
            text: modelData.name; on: modelData.connected
            value: busy ? "…" : modelData.connected ? (modelData.batteryAvailable ? Math.round(modelData.battery * 100) + " %" : "connected") : modelData.paired ? "" : "new"
            onClicked: mouse => { const d = modelData; mouse.button === Qt.LeftButton ? page.pick(d) : page.menu([[d.connected ? "Disconnect" : d.paired ? "Connect" : "Pair", () => page.pick(d)]].concat(d.paired ? [["Forget", () => d.forget()]] : []), line) }
        }
    }
    Caption { visible: page.problem !== ""; text: page.problem; color: "#ffffff" }
    Line { glyph: "keyboard"; text: "Pair with a code"; onClicked: page.advanced() }
}
