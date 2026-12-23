import QtQuick

// Flat button: the whole block answers, up to its edges.
MouseArea {
    id: area
    property string glyph
    property int size: 14
    property bool on: false
    property string badge: ""
    property color ground: "#1c1c21"
    property color idle: "#c4c4cc"
    implicitWidth: 28
    implicitHeight: 28
    hoverEnabled: true
    Rectangle { anchors.fill: parent; z: -1; color: area.pressed ? "#3a3a42" : area.containsMouse || area.on ? "#2b2b33" : area.ground }
    Text {
        id: sign
        anchors.centerIn: parent
        text: area.glyph
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: area.size }
        color: !area.enabled ? "#44444c" : area.containsMouse || area.on ? "#ffffff" : area.idle
    }
    Text { visible: area.badge !== ""; x: Math.round(parent.width / 2) + 4; y: 2; text: area.badge; color: "#ffffff"; font { pixelSize: 9; weight: Font.Bold } }
}
