import QtQuick
import "logic.js" as Logic

// Level, in three blocks: the icon is a switch, the strip is the value itself (its whole block answers), the number
// is for exact values: drag it or scroll on it for the smallest change, click it to type. A `label` is written on
// the strip instead of the number, and without an icon the strip starts at the edge.
Cells {
    id: area
    property string glyph
    property string label: ""
    property string unit: " %"
    property real from: 1
    property real to: 100
    property real step: 5
    property real fine: 1
    property real value: 0
    property real shown: value
    property bool off: false
    property bool fixed: false
    readonly property bool held: strip.pressed || number.pressed
    signal tapped()
    signal picked(real value)
    signal settled(real value)
    signal typing(bool on)
    onValueChanged: if (!held) shown = value
    // For a button outside that is held and pulled over the strip.
    function slideTo(x) { strip.pick(x - strip.x) }
    function set(v) { const n = Math.max(from, Math.min(to, v)); if (n !== shown) { shown = n; picked(n) } }
    readonly property color ink: off ? "#6b6b75" : "#ededf0"
    Tool { visible: area.glyph !== ""; implicitWidth: 36; size: 16; glyph: area.glyph; idle: area.ink; onClicked: area.tapped() }
    MouseArea {
        id: strip
        property real share: 1
        implicitHeight: 28
        hoverEnabled: true; preventStealing: true; enabled: !area.fixed
        // The whole left end is the lowest value, the whole right end the highest one.
        function pick(x) { area.set(Math.round((area.from + Math.max(0, Math.min(1, (x - 3) / (width - 6))) * (area.to - area.from)) / area.step) * area.step) }
        onPressed: mouse => pick(mouse.x)
        onPositionChanged: mouse => { if (pressed) pick(mouse.x) }
        onReleased: area.settled(area.shown)
        onWheel: wheel => { area.set(Logic.stepped(area.shown, wheel.angleDelta.y > 0 ? 1 : -1, area.step)); area.settled(area.shown) }
        Rectangle { anchors.fill: parent; color: "#1c1c21" }
        Rectangle { height: parent.height; width: Px.at(parent.width * Math.max(0, Math.min(1, (area.shown - area.from) / (area.to - area.from || 1)))); color: area.label !== "" ? "#4a4a53" : area.off ? "#3a3a42" : "#a5a5ae" }
        Text { visible: area.label !== ""; anchors { fill: parent; rightMargin: 8 } horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter; text: area.label; color: "#ededf0"; font { pixelSize: 11; features: ({tnum: 1}) } }
    }
    MouseArea {
        id: number
        property real startX: 0
        property real start: 0
        property bool moved: false
        visible: area.label === ""
        implicitWidth: area.unit === " %" ? 44 : 56; implicitHeight: 28
        hoverEnabled: true; preventStealing: true; cursorShape: Qt.SizeHorCursor
        onPressed: mouse => { startX = mouse.x; start = area.shown; moved = false }
        onPositionChanged: mouse => { if (!pressed) return; const by = Math.trunc((mouse.x - startX) / 5); if (by) moved = true; if (moved) area.set(start + by * area.fine) }
        onReleased: { if (moved) return area.settled(area.shown); field.text = String(Math.round(area.shown)); field.visible = true; field.forceActiveFocus(); field.selectAll() }
        onWheel: wheel => { area.set(area.shown + (wheel.angleDelta.y > 0 ? area.fine : -area.fine)); area.settled(area.shown) }
        Rectangle { anchors.fill: parent; color: number.containsMouse || field.visible ? "#2b2b33" : "#1c1c21" }
        Text { visible: !field.visible; anchors.fill: parent; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: Math.round(area.shown) + area.unit; color: area.ink; font { pixelSize: 12; features: ({tnum: 1}) } }
        TextInput {
            id: field
            // Left by a click anywhere else.
            property bool loose: true
            visible: false
            anchors.fill: parent
            horizontalAlignment: TextInput.AlignHCenter; verticalAlignment: TextInput.AlignVCenter
            color: "#ffffff"; font.pixelSize: 12; selectByMouse: true; selectionColor: "#4a4a53"; maximumLength: 5
            validator: RegularExpressionValidator { regularExpression: /[0-9]*/ }
            onActiveFocusChanged: { area.typing(activeFocus); if (!activeFocus) visible = false }
            onAccepted: { const v = parseInt(text); focus = false; visible = false; area.typing(false); if (!isNaN(v)) { area.set(v); area.settled(area.shown) } }
            Keys.onEscapePressed: { focus = false; visible = false; area.typing(false) }
        }
    }
}
