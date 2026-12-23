import QtQuick

// Big flat button of the top row: the whole cell answers, up to the edge of the screen.
MouseArea {
    id: area
    property string glyph
    property int size: 15
    property bool raised: false
    implicitHeight: 38
    hoverEnabled: true
    Rectangle { anchors.fill: parent; color: area.pressed ? "#3a3a42" : area.containsMouse ? "#26262d" : area.raised ? "#17171c" : "transparent" }
    Text {
        anchors.centerIn: parent
        text: area.glyph
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: area.size }
        color: !area.enabled ? "#34343b" : area.containsMouse ? "#ffffff" : "#c4c4cc"
    }
}
