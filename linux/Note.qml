import QtQuick
import Quickshell

// One notification: click opens it, the cross removes it. Drawn in the bar, never over the screen.
MouseArea {
    id: note
    property var entry: null
    property int lines: 3
    signal opened()
    readonly property var extra: entry ? entry.actions.filter(a => a.identifier !== "default" && a.text) : []
    // Only pictures handed over by the application itself; nothing is fetched.
    readonly property string picture: !entry ? "" : /^(image:|file:|\/)/.test(entry.image) ? entry.image : entry.appIcon ? Quickshell.iconPath(entry.appIcon, true) : Quickshell.iconPath(entry.desktopEntry || entry.appName.toLowerCase(), true)
    implicitHeight: words.implicitHeight + 12
    hoverEnabled: true
    onClicked: opened()
    Rectangle { anchors.fill: parent; color: "#17171c" }
    Rectangle { width: 2; height: parent.height; color: note.entry && note.entry.urgency === 2 ? "#f87171" : "#22c55e" }
    Image { id: icon; x: 8; y: 7; width: 16; height: 16; sourceSize: Qt.size(32, 32); fillMode: Image.PreserveAspectCrop; source: note.picture; visible: status === Image.Ready; asynchronous: true }
    Column {
        id: words
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: icon.visible ? 30 : 10; rightMargin: 6; topMargin: 6 }
        spacing: 1
        Text { width: parent.width - 22; text: note.entry ? note.entry.summary || note.entry.appName : ""; textFormat: Text.PlainText; elide: Text.ElideRight; color: note.containsMouse ? "#ffffff" : "#ededf0"; font { pixelSize: 12; weight: Font.DemiBold } }
        Text { width: parent.width; visible: text !== ""; text: note.entry ? note.entry.body.trim() : ""; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: note.lines; elide: Text.ElideRight; color: "#a5a5ae"; font.pixelSize: 11 }
        Flow {
            width: parent.width; spacing: 12; visible: note.extra.length > 0
            Repeater {
                model: note.extra
                Text {
                    required property var modelData
                    text: modelData.text; textFormat: Text.PlainText; height: 20; verticalAlignment: Text.AlignVCenter; font.pixelSize: 11; color: hit.containsMouse ? "#ffffff" : "#22c55e"
                    MouseArea { id: hit; anchors.fill: parent; hoverEnabled: true; onClicked: parent.modelData.invoke() }
                }
            }
        }
    }
    Glyph { anchors { right: parent.right; top: parent.top } implicitWidth: 26; implicitHeight: 26; size: 10; glyph: "\uf00d"; idle: "#6b6b75"; onClicked: note.entry.dismiss() }
}
