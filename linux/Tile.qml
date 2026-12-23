import QtQuick

// Icon with its name below: flat, the colour alone tells the state.
MouseArea {
    id: tile
    property string glyph
    property string text
    property string tip: ""
    property bool on: false
    property bool warn: false
    implicitWidth: 60; implicitHeight: 40
    hoverEnabled: true
    readonly property color ink: warn || on ? "#ffffff" : containsMouse ? "#c4c4cc" : "#77777f"
    onContainsMouseChanged: if (tip) containsMouse ? Tip.show(tip, tile) : Tip.hide(tile)
    onPressed: Tip.hide(tile)
    Text {
        anchors.horizontalCenter: parent.horizontalCenter; y: 7
        text: tile.glyph; color: tile.ink
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 13 }
    }
    Text { anchors.horizontalCenter: parent.horizontalCenter; y: 24; text: tile.text; color: tile.ink; font { pixelSize: 10; weight: tile.warn || tile.on ? Font.DemiBold : Font.Normal } }
}
