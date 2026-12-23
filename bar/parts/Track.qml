import QtQuick
import "../logic.js" as Logic

// A thin line to pull along: the whole height answers, only the line is seen. It wakes up under the pointer.
MouseArea {
    id: area
    property real from: 0
    property real to: 100
    property real step: 1
    // What one notch of the wheel does.
    property real notch: 5
    property real value: 0
    property real shown: value
    property bool fixed: false
    property bool off: false
    property color ink: "#a5a5ae"
    signal picked(real value)
    signal settled(real value)
    onValueChanged: if (!pressed) shown = value
    function set(v) { const n = Math.max(from, Math.min(to, v)); if (n !== shown) { shown = n; picked(n) } }
    // The whole left end is the lowest value, the whole right end the highest one.
    function pick(x) { set(Math.round((from + Math.max(0, Math.min(1, (x - 3) / (width - 6))) * (to - from)) / step) * step) }
    implicitHeight: 28
    hoverEnabled: true; preventStealing: true; enabled: !fixed
    onPressed: mouse => pick(mouse.x)
    onPositionChanged: mouse => { if (pressed) pick(mouse.x) }
    onReleased: settled(shown)
    onWheel: wheel => { set(Logic.stepped(shown, wheel.angleDelta.y > 0 ? 1 : -1, notch)); settled(shown) }
    readonly property bool awake: containsMouse || pressed
    Rectangle {
        id: line
        y: Px.at((parent.height - height) / 2); width: parent.width; height: Px.at(area.awake ? 6 : 3); color: Qt.rgba(1, 1, 1, .12)
        Rectangle { height: parent.height; width: Px.at(parent.width * Math.max(0, Math.min(1, (area.shown - area.from) / (area.to - area.from || 1)))); color: area.off ? "#4a4a53" : area.awake ? "#ffffff" : area.ink }
    }
}
