import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Networking

// Wi-Fi page: one click joins a known or open network, a protected one asks for its password.
ColumnLayout {
    id: page
    property bool sub: false
    signal back()
    signal closed()
    signal typing(bool on)
    signal menu(var actions, var source)
    signal advanced()
    spacing: 0
    readonly property var card: Networking.devices.values.find(d => d.type === DeviceType.Wifi) || null
    // Coarse steps of strength, so that rows do not move under the pointer.
    readonly property var list: !card || !Networking.wifiEnabled ? [] : card.networks.values.filter(n => n.name).sort((a, b) => b.connected - a.connected || b.known - a.known || Math.round(b.signalStrength * 3) - Math.round(a.signalStrength * 3) || a.name.localeCompare(b.name))
    property string asking: ""
    property string joining: ""
    property string problem: ""
    Binding { target: page.card; when: !!page.card; property: "scannerEnabled"; value: true }
    function simple(n) { return [WifiSecurityType.Wpa2Psk, WifiSecurityType.WpaPsk, WifiSecurityType.Sae].includes(n.security) }
    function open(n) { return n.security === WifiSecurityType.Open || n.security === WifiSecurityType.Owe }
    function pick(n) {
        problem = ""
        if (n.connected || n.stateChanging) return
        if (n.known || open(n)) { asking = ""; n.connect() }
        else if (simple(n)) asking = asking === n.name ? "" : n.name
        else advanced()
    }
    // The password goes through a pipe, never on a command line that other programs can read.
    Process {
        id: join
        property string secret: ""
        stdinEnabled: true
        onStarted: { write(secret + "\n"); secret = "" }
        stdout: StdioCollector { onStreamFinished: { page.problem = text.trim(); if (!page.problem) page.asking = ""; page.joining = "" } }
    }
    function send(name, password) { if (join.running) return; problem = ""; joining = name; join.secret = password; join.command = ["python3", Quickshell.shellDir + "/wifi.py", name]; join.running = true }

    Head {
        text: page.card ? "Wi-Fi" : "No Wi-Fi card"; value: Networking.wifiHardwareEnabled ? "" : "switched off on the computer"; sub: page.sub; onBack: page.back(); onClosed: page.closed()
        Glyph { implicitWidth: 32; implicitHeight: 32; visible: !!page.card; glyph: "\uf011"; on: Networking.wifiEnabled; onClicked: Networking.wifiEnabled = !Networking.wifiEnabled }
    }
    ListView {
        // Always the same height: networks come and go while one is being aimed at.
        Layout.fillWidth: true; Layout.fillHeight: true; Layout.preferredHeight: 336
        clip: true; boundsBehavior: Flickable.StopAtBounds
        model: ScriptModel { values: page.list }
        delegate: Column {
            id: row
            required property var modelData
            readonly property bool asked: page.asking === modelData.name
            width: ListView.view.width
            onAskedChanged: if (asked) password.forceActiveFocus()
            Line {
                id: line
                width: parent.width; acceptedButtons: Qt.LeftButton | Qt.RightButton
                glyph: "\uf1eb"; faint: 1 - row.modelData.signalStrength
                text: row.modelData.name; on: row.modelData.connected
                value: row.modelData.stateChanging || page.joining === row.modelData.name ? "connecting…" : row.modelData.connected ? "connected" : row.modelData.known ? "saved" : page.open(row.modelData) ? "open" : ""
                onClicked: mouse => {
                    if (mouse.button === Qt.LeftButton) return page.pick(row.modelData)
                    const n = row.modelData, a = [n.connected ? ["Disconnect", () => n.disconnect()] : ["Connect", () => page.pick(n)]]
                    page.menu(n.known ? a.concat([["Forget", () => n.forget()]]) : a, line)
                }
            }
            RowLayout {
                visible: row.asked; width: parent.width; spacing: 0
                Field {
                    id: password
                    property bool shown: false
                    Layout.fillWidth: true; Layout.preferredHeight: 28; hint: "Password"
                    echoMode: shown ? TextInput.Normal : TextInput.Password
                    inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                    onActiveFocusChanged: page.typing(activeFocus)
                    onAccepted: if (text.length >= 8) { page.send(row.modelData.name, text); text = "" } else page.problem = "At least 8 characters"
                    Keys.onEscapePressed: { text = ""; page.asking = ""; page.typing(false) }
                }
                Glyph { glyph: password.shown ? "\uf070" : "\uf06e"; onClicked: password.shown = !password.shown }
            }
            Caption { visible: row.asked && page.problem !== ""; width: parent.width; text: page.problem; color: "#ffffff" }
        }
    }
    Line { Layout.fillWidth: true; implicitHeight: 24; glyph: "\uf120"; text: "Advanced"; onClicked: page.advanced() }
}
