import QtQuick

// Flat icon action: no frame, no background. It only brightens under the pointer.
MouseArea {
    id: area
    property string glyph
    property bool on: false
    property int size: 16
    property color idle: "#8b8b94"
    implicitWidth: 28
    implicitHeight: 28
    hoverEnabled: true
    Sign { anchors.centerIn: parent; name: area.glyph; size: area.size; color: !area.enabled ? "#34343b" : area.on ? "#ffffff" : area.containsMouse ? "#d4d4da" : area.idle }
}
