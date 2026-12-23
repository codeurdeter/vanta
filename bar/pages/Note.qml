import QtQuick
import Quickshell
import "../parts"

// One notification, drawn in the bar, never over the screen: click opens it, the cross removes it.
// Unfolded when it arrives, then a single line.
MouseArea {
    id: note
    property var entry: null
    property int lines: 3
    property bool small: false
    property string age: ""
    signal opened()
    readonly property var extra: entry ? entry.actions.filter(a => a.identifier !== "default" && a.text) : []
    readonly property string body: entry ? entry.body.replace(/<[^>]*>/g, "").trim() : ""
    // Only pictures handed over by the application itself; nothing is fetched.
    readonly property string picture: !entry ? "" : /^(image:|file:|\/)/.test(entry.image) ? entry.image : entry.appIcon ? Quickshell.iconPath(entry.appIcon, true) : Quickshell.iconPath(entry.desktopEntry || entry.appName.toLowerCase(), true)
    readonly property bool urgent: !!entry && entry.urgency === 2
    implicitHeight: small ? 28 : words.implicitHeight + 14
    clip: true
    hoverEnabled: true
    onClicked: opened()
    Rectangle { anchors.fill: parent; color: note.containsMouse || cross.containsMouse ? "#1f1f25" : "#141418" }
    // White until it has been left alone for a while.
    Rectangle { width: 2; height: parent.height; color: note.urgent || !note.small ? "#ffffff" : "#3a3a42" }
    Icon { id: icon; x: 8; y: 6; width: 16; height: 16; sourceSize: Qt.size(32, 32); fillMode: Image.PreserveAspectCrop; source: note.picture; asynchronous: true }
    Text { visible: icon.status !== Image.Ready; x: 8; y: 6; width: 16; height: 16; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: "\uf0f3"; color: "#6b6b75"; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 11 } }
    Text {
        id: title
        x: 30; height: 28; verticalAlignment: Text.AlignVCenter
        width: Math.min(implicitWidth, note.small && note.body ? (corner.x - 30) * .6 : corner.x - 34)
        text: note.entry ? note.entry.summary || note.entry.appName : ""; textFormat: Text.PlainText; elide: Text.ElideRight
        color: note.small && !note.containsMouse ? "#c4c4cc" : "#ffffff"; font { pixelSize: 12; weight: Font.DemiBold }
    }
    Text { visible: note.small; x: title.x + title.width + 7; height: 28; width: Math.max(0, corner.x - x - 4); verticalAlignment: Text.AlignVCenter; text: note.body.replace(/\s+/g, " "); textFormat: Text.PlainText; elide: Text.ElideRight; color: "#77777f"; font.pixelSize: 11 }
    Item {
        id: corner
        anchors.right: parent.right; width: 30; height: 28
        Text { visible: !cross.visible; anchors { fill: parent; rightMargin: 8 } horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter; text: note.age; color: "#6b6b75"; font { pixelSize: 11; features: ({tnum: 1}) } }
        Glyph { id: cross; visible: note.containsMouse || containsMouse || note.age === ""; anchors.fill: parent; size: 12; glyph: "\uf00d"; idle: "#c4c4cc"; onClicked: note.entry.dismiss() }
    }
    Column {
        id: words
        visible: !note.small
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 30; rightMargin: 8; topMargin: 7 }
        spacing: 2
        Item { width: 1; height: 16 }
        Text { width: parent.width; visible: text !== ""; text: note.body; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: note.lines; elide: Text.ElideRight; color: "#a5a5ae"; font.pixelSize: 11 }
        Flow {
            width: parent.width; spacing: 14; visible: note.extra.length > 0
            Repeater {
                model: note.extra
                Text {
                    required property var modelData
                    text: modelData.text; textFormat: Text.PlainText; height: 22; verticalAlignment: Text.AlignVCenter; color: hit.containsMouse ? "#ffffff" : "#d4d4da"; font { pixelSize: 11; weight: Font.DemiBold }
                    MouseArea { id: hit; anchors.fill: parent; hoverEnabled: true; onClicked: parent.modelData.invoke() }
                }
            }
        }
    }
}
