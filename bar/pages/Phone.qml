import QtQuick
import Quickshell
import Quickshell.Io
import "../parts"

// The phone: its battery, ring it, send it the page on screen or files. Its notifications come with the others.
Stack {
    id: page
    property bool sub: false
    property string url: ""
    signal back()
    signal closed()
    signal menu(var actions, var source)
    property var phones: []
    property bool read: false
    property string problem: ""
    readonly property string tool: Quickshell.env("VANTA_BIN")
    readonly property bool known: phones.some(p => p.paired)
    Process { id: look; running: true; command: [page.tool, "phone", "list"]; stdout: StdioCollector { onStreamFinished: { try { page.phones = JSON.parse(text) } catch(e) { page.phones = [] } page.read = true } } }
    Timer { interval: 2000; repeat: true; running: page.visible; onTriggered: look.running = true }
    Process { id: task; stdout: StdioCollector { onStreamFinished: { page.problem = text.trim(); look.running = true } } }
    function tell(what, phone, more) { problem = ""; task.command = [tool, "phone", what, phone.id].concat(more ? [more] : []); task.running = true }
    Head { text: "Phone"; sub: page.sub; onBack: page.back(); onClosed: page.closed() }
    Repeater {
        model: ScriptModel { values: page.phones; objectProp: "id" }
        delegate: Stack {
            id: phone
            required property var modelData
            readonly property bool ready: modelData.paired && modelData.near
            Line {
                id: name
                implicitHeight: 32; glyph: phone.modelData.type === "tablet" ? "\uf3fa" : phone.modelData.type === "phone" ? "\uf3cd" : "\uf109"; text: phone.modelData.name; on: phone.ready
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                value: phone.ready ? (phone.modelData.charge >= 0 ? phone.modelData.charge + " %" + (phone.modelData.charging ? " +" : "") : "") : phone.modelData.paired ? "away" : phone.modelData.asks ? "accept" : phone.modelData.asked ? "waiting…" : "pair"
                onClicked: mouse => {
                    if (phone.modelData.paired) { if (mouse.button === Qt.RightButton) page.menu([["Forget this phone", () => page.tell("unpair", phone.modelData)]], name) }
                    else if (!phone.modelData.asked) page.tell(phone.modelData.asks ? "accept" : "pair", phone.modelData)
                }
            }
            Text { visible: phone.modelData.code !== ""; leftPadding: 28; bottomPadding: 4; text: "Same code on the phone? " + phone.modelData.code; color: "#c4c4cc"; font.pixelSize: 12; wrapMode: Text.Wrap; textFormat: Text.PlainText }
            Cells {
                visible: phone.ready
                Tile { glyph: "\uf0f3"; text: "Ring"; onClicked: page.tell("ring", phone.modelData) }
                Tile { glyph: "\uf0ac"; text: "Send page"; enabled: /^https?:/.test(page.url); onClicked: page.tell("page", phone.modelData, page.url) }
                Tile { glyph: "\uf15b"; text: "Send files"; onClicked: page.tell("file", phone.modelData) }
            }
        }
    }
    Text { visible: page.problem !== ""; leftPadding: 8; rightPadding: 8; topPadding: 4; text: page.problem; color: "#c4c4cc"; font.pixelSize: 12; wrapMode: Text.Wrap; textFormat: Text.PlainText }
    Text { visible: page.read && !page.known; leftPadding: 8; rightPadding: 8; topPadding: 4; bottomPadding: 8; text: "Install the KDE Connect app on the phone and open it on the same Wi-Fi: it appears here."; color: "#8b8b94"; font.pixelSize: 12; wrapMode: Text.Wrap }
}
