import QtQuick
import "../logic.js" as Logic

// A level always in sight: its sign, a line to pull along, its number. The wheel works anywhere on it.
Rectangle {
    id: gauge
    property string glyph
    property real value: 0
    property bool off: false
    property bool lit: false
    property real share: 1
    readonly property bool held: line.pressed
    signal picked(real value)
    // A click on the sign, and a right click anywhere.
    signal tapped()
    signal other()
    // Changed from the keyboard: it wakes up for a moment.
    function flash() { lit = true; calm.restart() }
    Timer { id: calm; interval: 1200; onTriggered: gauge.lit = false }
    implicitHeight: 32; color: "#1c1c21"
    readonly property bool awake: lit || over.hovered || held
    readonly property bool roomy: width >= 110
    HoverHandler { id: over }
    TapHandler { acceptedButtons: Qt.RightButton; onTapped: gauge.other() }
    WheelHandler { acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad; onWheel: wheel => gauge.picked(Math.max(1, Logic.stepped(gauge.value, wheel.angleDelta.y > 0 ? 1 : -1, 5))) }
    Tool { id: sign; width: Px.at(34); height: parent.height; bare: true; size: 18; glyph: gauge.glyph; idle: gauge.awake ? "#d4d4da" : "#8b8b94"; onClicked: gauge.tapped() }
    Track {
        id: line
        anchors { left: sign.right; right: gauge.roomy ? number.left : parent.right; rightMargin: gauge.roomy ? 0 : 10; top: parent.top; bottom: parent.bottom }
        from: 1; value: Math.max(1, gauge.value); off: gauge.off; ink: gauge.lit ? "#ffffff" : "#a5a5ae"
        onPicked: v => gauge.picked(v)
    }
    Text {
        id: number
        visible: gauge.roomy; anchors.right: parent.right; width: 38; height: parent.height; rightPadding: 9
        horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter
        text: Math.round(gauge.value); color: gauge.off ? "#55555e" : gauge.awake ? "#d4d4da" : "#8b8b94"; font { pixelSize: 11; features: ({tnum: 1}) }
    }
}
