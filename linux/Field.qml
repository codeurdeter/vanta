import QtQuick

// Text input: one plain surface. No outline, no change of shade: only the text and the caret tell that it is in use.
TextInput {
    id: field
    property string hint: ""
    property real share: 1
    property string glyph: ""
    property color hintColor: "#8b8b94"
    property color ground: "#1c1c21"
    leftPadding: glyph ? 35 : 8; rightPadding: 8; clip: true
    height: 28; verticalAlignment: TextInput.AlignVCenter
    color: "#ffffff"; font.pixelSize: 14; selectByMouse: true; selectionColor: "#4a4a53"
    Rectangle { anchors.fill: parent; z: -1; color: field.ground }
    HoverHandler { cursorShape: Qt.IBeamCursor }
    Text { visible: field.glyph !== ""; x: 10; width: 16; height: Math.min(36, parent.height); horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: field.glyph; color: "#c4c4cc"; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 14 } }
    Text { visible: !parent.text; anchors.fill: parent; leftPadding: field.leftPadding; verticalAlignment: Text.AlignVCenter; text: parent.hint; color: parent.hintColor; font.pixelSize: field.font.pixelSize; elide: Text.ElideRight }
}
