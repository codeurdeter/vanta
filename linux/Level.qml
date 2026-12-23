import QtQuick

// Level: the icon is a switch (tapped), the strip after it sets the value.
MouseArea {
    id: area
    property string glyph
    property string unit: " %"
    property real from: 0
    property real to: 100
    property real value: 0
    property real shown: value
    property color fill: "#26262d"
    property bool off: false
    readonly property int inset: 26
    signal tapped()
    signal picked(real value)
    signal settled(real value)
    implicitHeight: 28
    preventStealing: true
    hoverEnabled: true
    onValueChanged: if (!pressed) shown = value
    function pick(x) { shown = Math.round(from + Math.max(0, Math.min(1, (x - inset) / (width - inset))) * (to - from)); picked(shown) }
    property bool sliding: false
    onPressed: mouse => { sliding = mouse.x >= inset; if (sliding) pick(mouse.x) }
    onPositionChanged: mouse => { if (pressed && sliding) pick(mouse.x) }
    onReleased: { if (sliding) settled(shown); else tapped(); sliding = false }
    onWheel: wheel => { shown = Math.max(from, Math.min(to, shown + (wheel.angleDelta.y > 0 ? 1 : -1) * (to - from) / 20)); picked(shown); settled(shown) }
    Rectangle { color: "#141418"; anchors.fill: parent }
    Rectangle { color: area.containsMouse || area.pressed ? "#33333c" : area.fill; x: area.inset; height: parent.height; width: (parent.width - area.inset) * Math.max(0, Math.min(1, (area.shown - area.from) / (area.to - area.from))) }
    Text {
        width: area.inset; height: parent.height; text: area.glyph; color: area.off ? "#55555e" : "#c4c4cc"
        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 12 }
    }
    Text { anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } text: Math.round(area.shown) + area.unit; color: area.off ? "#55555e" : "#c4c4cc"; font.pixelSize: 12 }
}
