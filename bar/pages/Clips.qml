import QtQuick
import "../parts"
import "../logic.js" as Logic

// Clipboard: what was copied, newest first. One click or Enter pastes it, typing filters.
Stack {
    id: page
    property var clips: []
    property real room: 500
    property int choice: 0
    readonly property var rows: Logic.clipRows(find.text, clips)
    signal closed()
    function begin() { find.forceActiveFocus() }
    signal chosen(var clip)
    signal forgotten(var clip)
    signal cleared()
    onRowsChanged: choice = Math.max(0, Math.min(choice, rows.length - 1))
    Cells {
        Field {
            id: find
            hint: "Clipboard"; hintColor: "#ffffff"
            onTextEdited: page.choice = 0
            onAccepted: if (page.rows[page.choice]) page.chosen(page.rows[page.choice].clip)
            Keys.onEscapePressed: page.closed()
            Keys.onDownPressed: page.choice = Math.min(page.rows.length - 1, page.choice + 1)
            Keys.onUpPressed: page.choice = Math.max(0, page.choice - 1)
        }
        Tool { visible: page.clips.length > 0; implicitWidth: 32; implicitHeight: 32; glyph: "\uf1f8"; onClicked: page.cleared() }
        Tool { implicitWidth: 36; implicitHeight: 32; glyph: "\uf00d"; onClicked: page.closed() }
    }
    Caption { visible: page.rows.length === 0; text: page.clips.length ? "Nothing with these words" : "Nothing copied yet" }
    ListView {
        height: Math.min(contentHeight, page.room - y); spacing: Px.gap
        clip: true; boundsBehavior: Flickable.StopAtBounds; highlightMoveDuration: 0
        model: page.rows; currentIndex: page.choice
        delegate: Line {
            id: row
            required property var modelData
            required property int index
            readonly property bool picture: !!modelData.clip.image
            width: ListView.view.width; height: Px.at(picture ? 60 : 28); reserve: 26
            text: picture ? "" : modelData.text
            onClicked: page.chosen(modelData.clip)
            Icon { visible: row.picture; x: 8; y: 3; width: parent.width - 40; height: 54; fillMode: Image.PreserveAspectFit; horizontalAlignment: Image.AlignLeft; sourceSize.height: 108; asynchronous: true; source: visible ? "file://" + row.modelData.clip.image : "" }
            Glyph { visible: row.containsMouse || containsMouse; anchors { right: parent.right; verticalCenter: parent.verticalCenter } implicitWidth: 28; size: 11; glyph: "\uf00d"; idle: "#6b6b75"; onClicked: page.forgotten(row.modelData.clip) }
            Rectangle { z: -1; anchors.fill: parent; visible: row.index === page.choice; color: "#2b2b33"; Rectangle { width: 2; height: parent.height; color: "#ffffff" } }
        }
    }
}
