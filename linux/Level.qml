import QtQuick
import "logic.js" as Logic

// Level: the icon is a switch (tapped), the strip moves by steps, the number is for exact values:
// drag it or scroll on it for the smallest change, click it to type.
Item {
    id: area
    property string glyph
    property string unit: " %"
    property real from: 1
    property real to: 100
    property real step: 5
    property real fine: 1
    property real value: 0
    property real shown: value
    property bool off: false
    readonly property int inset: 30
    readonly property int room: 44
    readonly property bool held: strip.pressed || number.pressed
    signal tapped()
    signal picked(real value)
    signal settled(real value)
    signal typing(bool on)
    implicitHeight: 20
    onValueChanged: if (!held) shown = value
    function set(v) { const n = Math.max(from, Math.min(to, v)); if (n !== shown) { shown = n; picked(n) } }
    readonly property color ink: off ? "#6b6b75" : "#ededf0"
    MouseArea {
        id: icon
        width: area.inset; height: parent.height; hoverEnabled: true
        onClicked: area.tapped()
        Text { anchors.fill: parent; text: area.glyph; color: area.ink; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 14 } }
    }
    MouseArea {
        id: strip
        x: area.inset; width: parent.width - area.inset - area.room; height: parent.height
        hoverEnabled: true; preventStealing: true
        // The whole left end is the lowest value, the whole right end the highest one.
        function pick(x) { area.set(Math.round((area.from + Math.max(0, Math.min(1, (x - 3) / (width - 6))) * (area.to - area.from)) / area.step) * area.step) }
        onPressed: mouse => pick(mouse.x)
        onPositionChanged: mouse => { if (pressed) pick(mouse.x) }
        onReleased: area.settled(area.shown)
        onWheel: wheel => { area.set(Logic.stepped(area.shown, wheel.angleDelta.y > 0 ? 1 : -1, area.step)); area.settled(area.shown) }
        // One plain line that never changes shape; the whole height of the row answers.
        Rectangle {
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter } height: 4; color: "#2b2b33"
            Rectangle { height: parent.height; width: Math.round(parent.width * Math.max(0, Math.min(1, (area.shown - area.from) / (area.to - area.from)))); color: area.off ? "#44444c" : "#d4d4da" }
        }
    }
    MouseArea {
        id: number
        property real startX: 0
        property real start: 0
        property bool moved: false
        anchors.right: parent.right; width: area.room; height: parent.height
        visible: !field.visible
        hoverEnabled: true; preventStealing: true; cursorShape: Qt.SizeHorCursor
        onPressed: mouse => { startX = mouse.x; start = area.shown; moved = false }
        onPositionChanged: mouse => { if (!pressed) return; const by = Math.trunc((mouse.x - startX) / 5); if (by) moved = true; if (moved) area.set(start + by * area.fine) }
        onReleased: { if (moved) return area.settled(area.shown); field.text = String(Math.round(area.shown)); field.visible = true; field.forceActiveFocus(); field.selectAll() }
        onWheel: wheel => { area.set(area.shown + (wheel.angleDelta.y > 0 ? area.fine : -area.fine)); area.settled(area.shown) }
        Text { anchors { fill: parent; rightMargin: 8 } horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter; text: Math.round(area.shown) + area.unit; color: area.ink; font { pixelSize: 12; features: ({tnum: 1}) } }
    }
    TextInput {
        id: field
        // Left by a click anywhere else.
        property bool loose: true
        visible: false
        anchors.right: parent.right; width: area.room; height: parent.height
        rightPadding: 8; horizontalAlignment: TextInput.AlignRight; verticalAlignment: TextInput.AlignVCenter
        color: "#ffffff"; font.pixelSize: 12; selectByMouse: true; selectionColor: "#4a4a53"; maximumLength: 5
        validator: RegularExpressionValidator { regularExpression: /[0-9]*/ }
        Rectangle { anchors { fill: parent; margins: 1; leftMargin: 8 } z: -1; color: "#000000"; border { width: 1; color: "#c4c4cc" } }
        onActiveFocusChanged: { area.typing(activeFocus); if (!activeFocus) visible = false }
        onAccepted: { const v = parseInt(text); focus = false; visible = false; area.typing(false); if (!isNaN(v)) { area.set(v); area.settled(area.shown) } }
        Keys.onEscapePressed: { focus = false; visible = false; area.typing(false) }
    }
}
