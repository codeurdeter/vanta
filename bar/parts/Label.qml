import QtQuick

// Name of a line of settings, after its sign: the same width for all, so what follows is aligned.
Item {
    property string text
    property string glyph: ""
    readonly property bool named: glyph === "" || parent && parent.width >= 300
    readonly property real own: (glyph ? 32 : 0) + (named ? 100 : 0)
    implicitHeight: 34
    Rectangle { anchors.fill: parent; color: "#151519" }
    Sign { visible: parent.glyph !== ""; width: 32; height: parent.height; name: parent.glyph; size: 16; color: "#c4c4cc" }
    Text { visible: parent.named; anchors { fill: parent; leftMargin: parent.glyph ? 32 : 0 } verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; text: parent.text; color: "#c4c4cc"; font.pixelSize: 12 }
}
