import QtQuick

TextInput {
    property string hint: ""
    property color hintColor: "#6b6b75"
    leftPadding: 8; rightPadding: 8; clip: true
    height: 28; verticalAlignment: TextInput.AlignVCenter
    color: "#ededf0"; font.pixelSize: 12; selectByMouse: true; selectionColor: "#4a4a53"
    Rectangle { anchors.fill: parent; z: -1; color: "#141418" }
    Text { visible: !parent.text; anchors.fill: parent; leftPadding: 8; verticalAlignment: Text.AlignVCenter; text: parent.hint; color: parent.hintColor; font.pixelSize: 12; elide: Text.ElideRight }
}
