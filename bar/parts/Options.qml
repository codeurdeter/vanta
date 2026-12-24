import QtQuick
import "../logic.js" as Logic

// What can be done with a tab, unfolded under it. First the side of the screen it takes, with the pages that are there: each
// drawing is what will be seen, its own page in white. Then the places it has for itself, and the rest. Every choice always
// has the same place; the ones that make no sense for this tab are only dim.
Column {
    id: options
    // "left", "right", "up", "down", "alone", "float" or "bar"; "" when it shares its part of the screen.
    property string place: "alone"
    // Titles of the pages it is shown with, or would be. None: it is the one on the screen. Four pages at most, two by two:
    // the fourth one only chooses its column, and there is no room for a fifth.
    property var mates: []
    readonly property int count: mates.length + 1
    readonly property string names: mates.length > 2 ? mates[0] + " and " + (mates.length - 1) + " others" : mates.join(" and ")
    // The choice under the pointer.
    property string aimed: ""
    // Height of a row of the list: what unfolds is always a whole number of them.
    property real line: 32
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
    component Place: Choice {
        id: choice
        property string to
        readonly property bool side: ["left", "right", "up", "down"].includes(to)
        on: options.place === to; enabled: !on && (!side || options.count > 1 && options.count < 4 || options.count === 4 && (to === "left" || to === "right"))
        onContainsMouseChanged: if (containsMouse) options.aimed = to; else if (options.aimed === to) options.aimed = ""
        onClicked: options.placed(to)
        Item {
            x: Px.at((parent.width - 40) / 2); y: Px.at((parent.height - 45) / 2); width: 40; height: 25
            Repeater {
                model: Logic.drawn(choice.side ? Logic.sided(choice.to, Math.max(2, Math.min(4, options.count))) : Logic.shapes[choice.to], 40, 25, 1)
                delegate: Rectangle {
                    required property var modelData
                    x: Px.at(modelData.x); y: Px.at(modelData.y); width: Px.at(modelData.w); height: Px.at(modelData.h)
                    readonly property bool raised: choice.live || choice.on
                    color: modelData.mine ? choice.ink : modelData.bar ? (raised ? "#7a7a85" : "#5c5c67") : raised ? "#5b5b66" : "#41414a"
                    // What floats is over the page: a dark line all around it.
                    Rectangle { visible: modelData.mine && choice.to === "float"; z: -1; anchors { fill: parent; margins: -1 } color: "#0b0b0e" }
                }
            }
        }
    }
    // With whom, then what the choice under the pointer does, in words.
    component Said: Text {
        leftPadding: 12; rightPadding: 12; verticalAlignment: Text.AlignVCenter
        readonly property var words: ({left: "On the left of ", right: "On the right of ", up: "Above ", down: "Under "})
        text: options.aimed === "alone" ? "The whole screen" : options.aimed === "float" ? "In front of everything" : options.aimed === "bar" ? "At the bottom of the bar"
            : options.count < 2 ? "On the screen now: choose from another tab" : options.count > 4 ? "Four pages at most on the screen" : (words[options.aimed] || "With ") + options.names
        elide: Text.ElideRight; textFormat: Text.PlainText; font.pixelSize: 12; color: options.aimed ? "#ffffff" : "#8b8b94"
    }
    Said { visible: !options.flat; width: parent.width; height: Px.at(24) }
    Cells {
        visible: !options.flat; width: parent.width; height: options.line * 2 - Px.at(8)
        Place { to: "left"; word: "Left" }
        Place { to: "right"; word: "Right" }
        Place { to: "up"; word: "Up" }
        Place { to: "down"; word: "Down" }
    }
    Cells {
        width: parent.width; height: options.flat ? options.line * 2 : options.line * 2 - Px.at(16)
        Place { visible: options.flat; to: "left"; word: "Left" }
        Place { visible: options.flat; to: "right"; word: "Right" }
        Place { visible: options.flat; to: "up"; word: "Up" }
        Place { visible: options.flat; to: "down"; word: "Down" }
        Place { share: options.flat ? 1 : 2; to: "alone"; word: "Alone" }
        Place { to: "float"; word: "Float" }
        Place { to: "bar"; word: "Bar" }
    }
    Cells {
        width: parent.width; height: options.line - Px.gap
        Said { property real share: 3; visible: options.flat }
        Choice { word: options.pinned ? "Unpin" : "Pin"; onClicked: options.asked("pin") }
        Choice { word: "Duplicate"; enabled: options.tab; onClicked: options.asked("duplicate") }
        Choice { word: "Sleep"; enabled: options.sleepy; onClicked: options.asked("sleep") }
        Choice { word: "New space"; onClicked: options.asked("space") }
    }
    Cells {
        visible: options.spaces.length > 0; width: parent.width; height: options.line
        Repeater { model: options.spaces; delegate: Choice { required property var modelData; word: "To " + modelData.name; onClicked: options.moved(modelData.id) } }
    }
}
