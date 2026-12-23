import QtQuick

// Flat button: the whole block answers, up to its edges.
MouseArea {
    id: area
    property string glyph
    // Written instead of a sign.
    property string word: ""
    property int size: 18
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
    Row {
        anchors.centerIn: parent; spacing: 3
        visible: area.word === ""
        Sign { id: sign; name: area.glyph; size: area.size; color: !area.enabled ? "#44444c" : area.containsMouse || area.on ? "#ffffff" : area.idle }
        // How many: always written the same way, right after the sign.
        Text { visible: area.badge !== ""; height: sign.height; verticalAlignment: Text.AlignVCenter; text: area.badge; color: sign.color; font { pixelSize: 12; features: ({tnum: 1}) } }
    }
    Text { visible: area.word !== ""; anchors.centerIn: parent; text: area.word; color: sign.color; font { pixelSize: 12; features: ({tnum: 1}) } }
}
