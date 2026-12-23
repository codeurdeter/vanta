import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Bluetooth

// Bluetooth page: one click connects, disconnects or pairs.
ColumnLayout {
    id: page
    property bool sub: false
    signal back()
    signal closed()
    signal menu(var actions, var source)
    signal advanced()
    spacing: 0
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
        Glyph { implicitWidth: 32; implicitHeight: 32; visible: !!page.adapter; glyph: "\uf011"; on: page.powered; onClicked: page.adapter.enabled = !page.adapter.enabled }
    }
    ListView {
        Layout.fillWidth: true; Layout.fillHeight: true; Layout.preferredHeight: 224
        clip: true; boundsBehavior: Flickable.StopAtBounds
        model: ScriptModel { values: page.list }
        delegate: Line {
            id: line
            required property var modelData
            readonly property bool busy: page.pairing === modelData.address || modelData.state === BluetoothDeviceState.Connecting || modelData.state === BluetoothDeviceState.Disconnecting
            width: ListView.view.width; acceptedButtons: Qt.LeftButton | Qt.RightButton
            glyph: /headset|headphone|audio/.test(modelData.icon) ? "\uf025" : /mouse/.test(modelData.icon) ? "\uf8cc" : /keyboard/.test(modelData.icon) ? "\uf11c" : /phone/.test(modelData.icon) ? "\uf3cd" : /gaming/.test(modelData.icon) ? "\uf11b" : "\uf111"
            text: modelData.name; on: modelData.connected
            value: busy ? "…" : modelData.connected ? (modelData.batteryAvailable ? Math.round(modelData.battery * 100) + " %" : "connected") : modelData.paired ? "" : "new"
            onClicked: mouse => { const d = modelData; mouse.button === Qt.LeftButton ? page.pick(d) : page.menu([[d.connected ? "Disconnect" : d.paired ? "Connect" : "Pair", () => page.pick(d)]].concat(d.paired ? [["Forget", () => d.forget()]] : []), line) }
        }
    }
    Caption { visible: page.problem !== ""; text: page.problem; color: "#ffffff" }
    Line { Layout.fillWidth: true; implicitHeight: 24; glyph: "\uf11c"; text: "Pair with a code"; onClicked: page.advanced() }
}
