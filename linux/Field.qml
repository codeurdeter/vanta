import QtQuick

// Text input: the only outlined black box of the bar, so that it never looks like a row. Bright while typing.
TextInput {
    id: field
    property string hint: ""
    property string glyph: ""
    property color hintColor: "#6b6b75"
    leftPadding: glyph ? 35 : 8; rightPadding: 8; clip: true
    height: 28; verticalAlignment: TextInput.AlignVCenter
    color: "#ffffff"; font.pixelSize: 12; selectByMouse: true; selectionColor: "#4a4a53"
    Rectangle { anchors.fill: parent; z: -1; color: "#000000"; border { width: 1; color: field.activeFocus ? "#c4c4cc" : over.hovered ? "#6b6b75" : "#33333c" } }
    HoverHandler { id: over; cursorShape: Qt.IBeamCursor }
    Text { visible: field.glyph !== ""; x: 10; width: 16; height: Math.min(32, parent.height); horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: field.glyph; color: field.activeFocus ? "#ffffff" : "#8b8b94"; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 } }
    Text { visible: !parent.text; anchors.fill: parent; leftPadding: field.leftPadding; verticalAlignment: Text.AlignVCenter; text: parent.hint; color: parent.hintColor; font.pixelSize: 12; elide: Text.ElideRight }
}
