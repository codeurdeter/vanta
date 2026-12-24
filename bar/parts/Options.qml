import QtQuick
import "../logic.js" as Logic

// What can be done with a tab, unfolded under it: first where it is seen, drawn and named, then the rest. Every choice
// always has the same place; the ones that make no sense for this tab are only dim.
Column {
    id: options
    // "alone", "beside", "below", "float" or "bar".
    property string place: "alone"
    // Shown with others: how many they are, and whether it is the first.
    property int together: 1
    property bool first: false
    // Otherwise the page on the screen, which it goes beside or below, and how many are there. None for that page itself.
    property string host: ""
    property int hosts: 0
    readonly property bool many: together > 1 ? together > 3 : hosts > 2
    property bool flat: false
    property bool pinned: false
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
        // The one it has now is not a choice: bright, with a line under it, and nothing happens under the pointer.
        readonly property bool live: containsMouse && !on
        readonly property color ink: on ? "#ffffff" : !enabled ? "#3a3a42" : live ? "#ffffff" : "#8b8b94"
        Rectangle { anchors.fill: parent; color: Qt.rgba(1, 1, 1, parent.on ? .06 : !parent.live ? 0 : parent.pressed ? .14 : .07) }
        Rectangle { visible: parent.on; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 2; color: "#ffffff" }
        Text { id: word; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 28; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; color: parent.ink; font.pixelSize: 12; elide: Text.ElideRight; textFormat: Text.PlainText }
    }
    Cells {
        width: parent.width
        Repeater {
            model: [["alone", "Alone"], ["beside", "Beside"], ["below", "Below"], ["float", "Float"], ["bar", "Bar"]]
            delegate: Choice {
                id: choice
                required property var modelData
                readonly property bool other: on && options.first
                readonly property string shape: !other ? modelData[0] : modelData[0] === "beside" ? "left" : modelData[0] === "below" ? "above" : modelData[0]
                implicitHeight: 58; word: other && modelData[0] === "below" ? "Above" : modelData[1]; on: options.place === modelData[0]; enabled: !on && (modelData[0] !== "beside" && modelData[0] !== "below" || (options.together > 1 || options.hosts > 0) && !(options.many && modelData[0] === "below"))
                onClicked: options.placed(modelData[0])
                Item {
                    x: Px.at((parent.width - 40) / 2); y: Px.at(8); width: 40; height: 25
                    Repeater {
                        model: Logic.drawn(Logic.shapes[choice.shape], 40, 25, 1)
                        delegate: Rectangle {
                            required property var modelData
                            x: Px.at(modelData.x); y: Px.at(modelData.y); width: Px.at(modelData.w); height: Px.at(modelData.h)
                            color: modelData.mine ? choice.ink : modelData.bar ? "#5c5c67" : "#41414a"
                            // What floats is over the page: a dark line all around it.
                            Rectangle { visible: modelData.mine && choice.shape === "float"; z: -1; anchors { fill: parent; margins: -1 } color: "#0b0b0e" }
                        }
                    }
                }
            }
        }
    }
    // What Beside and Below are about, said before the click. In a wide bar, on the line of the other choices.
    component Said: Text {
        leftPadding: 12; rightPadding: 12; verticalAlignment: Text.AlignVCenter
        text: options.together > 1 ? (options.many ? "Below: three pages at most" : "Beside, below: turns these " + options.together + " pages") : options.hosts > 0 ? (options.many ? "Beside: " : "Beside or below: ") + options.host : "Beside, below: from another tab"
        elide: Text.ElideRight; textFormat: Text.PlainText; font.pixelSize: 12; color: "#8b8b94"
    }
    Said { visible: !options.flat; width: parent.width; height: Px.at(22) }
    Cells {
        width: parent.width
        Said { property real share: 3; visible: options.flat; height: Px.at(28) }
        Choice { word: options.pinned ? "Unpin" : "Pin"; onClicked: options.asked("pin") }
        Choice { word: "Duplicate"; enabled: options.tab; onClicked: options.asked("duplicate") }
        Choice { word: "Sleep"; enabled: options.sleepy; onClicked: options.asked("sleep") }
        Choice { word: "New space"; onClicked: options.asked("space") }
    }
    Cells {
        visible: options.spaces.length > 0; width: parent.width
        Repeater { model: options.spaces; delegate: Choice { required property var modelData; word: "To " + modelData.name; onClicked: options.moved(modelData.id) } }
    }
}
