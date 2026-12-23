import QtQuick
import "../logic.js" as Logic

// What can be done with a tab, unfolded under it: first where it is seen, drawn and named, then the rest. Every choice
// always has the same place; the ones that make no sense for this tab are only dim.
Column {
    id: options
    // "alone", "beside", "float" or "bar".
    property string place: "alone"
    property bool pinned: false
    property bool glued: false
    property bool tab: true
    property bool sleepy: false
    // The other spaces, as {id, name}.
    property var spaces: []
    signal placed(string where)
    signal asked(string what)
    signal moved(string space)
    component Choice: MouseArea {
        property real share: 1
        property alias word: word.text
        property bool on: false
        implicitHeight: 28; hoverEnabled: true
        readonly property color ink: !enabled ? "#3a3a42" : on || containsMouse ? "#ffffff" : "#8b8b94"
        Rectangle { anchors.fill: parent; color: Qt.rgba(1, 1, 1, parent.pressed ? .14 : parent.containsMouse ? .07 : 0) }
        Text { id: word; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 28; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; color: parent.ink; font.pixelSize: 12; elide: Text.ElideRight; textFormat: Text.PlainText }
    }
    Cells {
        width: parent.width
        Repeater {
            model: [["alone", "Alone"], ["beside", "Beside"], ["float", "Floating"], ["bar", "In the bar"]]
            delegate: Choice {
                id: choice
                required property var modelData
                implicitHeight: 58; word: modelData[1]; on: options.place === modelData[0]
                onClicked: options.placed(modelData[0])
                Item {
                    x: Px.at((parent.width - 40) / 2); y: Px.at(8); width: 40; height: 25
                    Repeater {
                        model: Logic.drawn(Logic.shapes[choice.modelData[0]], 40, 25, 1)
                        delegate: Rectangle {
                            required property var modelData
                            x: Px.at(modelData.x); y: Px.at(modelData.y); width: Px.at(modelData.w); height: Px.at(modelData.h)
                            color: modelData.mine ? choice.ink : "#3a3a42"
                        }
                    }
                }
            }
        }
    }
    Cells {
        width: parent.width
        Choice { word: options.pinned ? "Unpin" : "Pin"; onClicked: options.asked("pin") }
        Choice { word: "Duplicate"; enabled: options.tab; onClicked: options.asked("duplicate") }
        Choice { word: "Sleep"; enabled: options.sleepy; onClicked: options.asked("sleep") }
        Choice { word: options.glued ? "To the list" : "To bottom"; onClicked: options.asked("glue") }
    }
    Cells {
        width: parent.width
        Repeater { model: options.spaces; delegate: Choice { required property var modelData; word: "To " + modelData.name; onClicked: options.moved(modelData.id) } }
        Choice { word: "New space"; onClicked: options.asked("space") }
    }
}
