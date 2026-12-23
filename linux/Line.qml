import QtQuick

// Flat text action, used for every choice and command of the panels.
MouseArea {
    id: area
    property string text
    property string glyph: ""
    property string icon: ""
    property string value: ""
    property int reserve: 0
    // 0 to 1: how pale the icon is.
    property real faint: 0
    property bool on: false
    property bool centered: false
    property real share: 1
    property color ground: "#151519"
    property color idle: centered ? "#a5a5ae" : "#c4c4cc"
    implicitHeight: 28
    implicitWidth: label.implicitWidth + 16
    hoverEnabled: true
    Rectangle { anchors.fill: parent; z: -2; color: area.pressed && area.enabled ? "#3a3a42" : area.on ? "#2b2b33" : area.containsMouse ? "#212127" : area.ground }
    readonly property color ink: !enabled ? "#44444c" : on || containsMouse ? "#ffffff" : idle
    Text {
        id: mark
        visible: area.glyph !== ""
        width: 28; height: parent.height
        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        text: area.glyph
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 }
        color: area.ink; opacity: 1 - .75 * Math.max(0, Math.min(1, area.faint))
    }
    Icon {
        id: picture
        visible: area.icon !== ""
        x: 6; anchors.verticalCenter: parent.verticalCenter
        width: 16; height: 16; sourceSize: Qt.size(32, 32)
        source: area.icon
    }
    Text {
        id: label
        anchors { left: parent.left; right: info.left; top: parent.top; bottom: parent.bottom; leftMargin: mark.visible || picture.visible ? 28 : area.centered ? 0 : 8 }
        horizontalAlignment: area.centered ? Text.AlignHCenter : Text.AlignLeft
        verticalAlignment: Text.AlignVCenter
        text: area.text; elide: Text.ElideRight; font { pixelSize: 12; weight: Font.Normal } color: area.ink
    }
    Text {
        id: info
        anchors { right: parent.right; top: parent.top; bottom: parent.bottom; rightMargin: (text ? 8 : 0) + area.reserve }
        width: Math.min(implicitWidth, parent.width / 2)
        verticalAlignment: Text.AlignVCenter
        text: area.value; elide: Text.ElideRight; font.pixelSize: 12; color: "#6b6b75"
    }
}
