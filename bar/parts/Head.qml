import QtQuick

// Top line of a panel: its name, its own tools, and a cross that is always in the same corner.
Cells {
    id: head
    property string text
    property string value: ""
    property bool sub: false
    signal back()
    signal closed()
    // The tools given inside come between the name and the cross.
    default property alias tools: extra.data
    Line { implicitHeight: 32; ground: "#1c1c21"; glyph: head.sub ? "chevron-left" : ""; text: head.text; value: head.value; idle: "#ffffff"; onClicked: head.sub ? head.back() : head.closed() }
    Row { id: extra; spacing: Px.gap; }
    Tool { implicitWidth: 36; implicitHeight: 32; glyph: "x"; onClicked: head.closed() }
}
