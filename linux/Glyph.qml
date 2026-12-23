import QtQuick

// Flat icon action: no frame, no background. It only brightens under the pointer.
MouseArea {
    id: area
    property string glyph
    property string tip: ""
    property string badge: ""
    property bool on: false
    property int size: 12
    property color idle: "#8b8b94"
    implicitWidth: 28
    implicitHeight: 28
    hoverEnabled: true
    onContainsMouseChanged: if (tip) containsMouse ? Tip.show(tip, area) : Tip.hide(area)
    onPressed: Tip.hide(area)
    Text {
        anchors.centerIn: parent
        text: area.glyph
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: area.size }
        color: !area.enabled ? "#34343b" : area.on ? "#ffffff" : area.containsMouse ? "#d4d4da" : area.idle
    }
    Text { visible: area.badge !== ""; x: parent.width / 2 + 5; y: parent.height / 2 - 12; text: area.badge; color: "#ffffff"; font { pixelSize: 9; weight: Font.Bold } }
}
