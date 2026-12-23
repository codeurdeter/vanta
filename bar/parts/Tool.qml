import QtQuick

// Flat button: the whole block answers, up to its edges.
MouseArea {
    id: area
    property string glyph
    // Written instead of a sign.
    property string word: ""
    property int size: 14
    property bool on: false
    property string badge: ""
    property color ground: "#1c1c21"
    property color idle: "#c4c4cc"
    // Part of a larger block: no ground of its own.
    property bool bare: false
    implicitWidth: 28
    implicitHeight: 28
    hoverEnabled: true
    Rectangle { anchors.fill: parent; z: -1; color: area.bare ? Qt.rgba(1, 1, 1, area.pressed ? .16 : area.containsMouse || area.on ? .08 : 0) : area.pressed ? "#3a3a42" : area.containsMouse || area.on ? "#2b2b33" : area.ground }
    Text {
        id: sign
        anchors.centerIn: parent
        text: area.glyph
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: area.size }
        visible: area.word === ""
        color: !area.enabled ? "#44444c" : area.containsMouse || area.on ? "#ffffff" : area.idle
    }
    Text { visible: area.word !== ""; anchors.centerIn: parent; text: area.word; color: sign.color; font { pixelSize: 12; features: ({tnum: 1}) } }
    Text { visible: area.badge !== ""; x: Math.round(parent.width / 2) + 4; y: 2; text: area.badge; color: "#ffffff"; font { pixelSize: 9; weight: Font.Bold } }
}
