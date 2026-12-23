import QtQuick

// Icon with its name below: flat, the colour alone tells the state.
MouseArea {
    id: tile
    property string glyph
    property string text
    property bool on: false
    property bool warn: false
    property real share: 1
    implicitWidth: 60; implicitHeight: 44
    hoverEnabled: true
    Rectangle { anchors.fill: parent; z: -1; color: tile.pressed ? "#3a3a42" : tile.on || tile.warn ? "#2b2b33" : tile.containsMouse ? "#212127" : "#151519" }
    readonly property color ink: warn || on ? "#ffffff" : containsMouse ? "#ffffff" : "#a5a5ae"
    Text {
        anchors.horizontalCenter: parent.horizontalCenter; y: 8
        text: tile.glyph; color: tile.ink
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 13 }
    }
    Text { anchors.horizontalCenter: parent.horizontalCenter; y: 26; text: tile.text; color: tile.ink; font { pixelSize: 10 } }
}
