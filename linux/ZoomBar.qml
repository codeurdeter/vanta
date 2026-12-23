import QtQuick

// Screen zoom from 50 to 250 % in steps of 5. Applied on release: the bar itself is zoomed too,
// so a live change would move it away from the pointer.
Item {
    id: bar
    property int value: 100
    property int wanted: value
    property real share: 1
    signal picked(int percent)
    implicitHeight: 40
    Rectangle { anchors.fill: parent; color: "#151519" }
    onValueChanged: if (!strip.pressed) wanted = value
    function at(percent) { return (percent - 50) / 200 * width }
    function step(by) { wanted = Math.max(50, Math.min(250, Math.round(wanted / 5) * 5 + by)); settle.restart() }
    Timer { id: settle; interval: 450; onTriggered: if (bar.wanted !== bar.value) bar.picked(bar.wanted) }
    MouseArea {
        id: strip
        width: parent.width; height: 26
        hoverEnabled: true; preventStealing: true
        function pick(x) { settle.stop(); bar.wanted = Math.max(50, Math.min(250, Math.round((50 + x / width * 200) / 5) * 5)) }
        onPressed: mouse => pick(mouse.x)
        onPositionChanged: mouse => { if (pressed) pick(mouse.x) }
        onReleased: if (bar.wanted !== bar.value) bar.picked(bar.wanted)
        onWheel: wheel => bar.step(wheel.angleDelta.y > 0 ? 5 : -5)
        Rectangle { anchors.fill: parent; color: "#1c1c21" }
        Rectangle { height: parent.height; width: bar.at(bar.wanted); color: strip.containsMouse || strip.pressed ? "#4a4a53" : "#3a3a42" }
        Repeater {
            model: [75, 100, 125, 150, 175, 200, 225]
            Rectangle { required property int modelData; x: Math.round(bar.at(modelData)); width: 1; height: modelData === 100 ? 26 : modelData % 50 ? 5 : 9; anchors.bottom: parent.bottom; color: modelData === 100 ? "#8b8b94" : "#4a4a53" }
        }
        Rectangle { x: Math.max(0, Math.min(parent.width - 3, Math.round(bar.at(bar.wanted)) - 1)); width: 3; height: parent.height; color: "#ffffff" }
    }
    Repeater {
        model: [50, 100, 150, 200, 250]
        Text {
            required property int modelData
            y: 27; x: Math.max(1, Math.min(bar.width - width - 1, bar.at(modelData) - width / 2))
            text: modelData; font.pixelSize: 9; color: modelData === 100 ? "#c4c4cc" : "#6b6b75"
            MouseArea { anchors.fill: parent; anchors.margins: -3; onClicked: bar.picked(parent.modelData) }
        }
    }
}
