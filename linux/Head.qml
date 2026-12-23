import QtQuick
import QtQuick.Layouts

// Top line of a panel: its name, its own tools, and a large cross that is always in the same corner.
RowLayout {
    id: head
    property string text
    property string value: ""
    property bool sub: false
    default property alias tools: extra.data
    signal back()
    signal closed()
    Layout.fillWidth: true; spacing: 0
    Line { Layout.fillWidth: true; implicitHeight: 32; glyph: head.sub ? "\uf053" : ""; text: head.text; value: head.value; on: true; onClicked: head.sub ? head.back() : head.closed() }
    RowLayout { id: extra; spacing: 0 }
    Glyph { implicitWidth: 40; implicitHeight: 32; size: 14; glyph: "\uf00d"; idle: "#c4c4cc"; onClicked: head.closed() }
}
