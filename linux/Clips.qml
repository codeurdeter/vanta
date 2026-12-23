import QtQuick
import QtQuick.Layouts
import "logic.js" as Logic

// Clipboard: what was copied, newest first. One click or Enter pastes it, typing filters.
ColumnLayout {
    id: page
    property var clips: []
    property int choice: 0
    readonly property var rows: Logic.clipRows(find.text, clips)
    signal closed()
    signal chosen(var clip)
    signal forgotten(var clip)
    signal cleared()
    spacing: 0
    onRowsChanged: choice = Math.max(0, Math.min(choice, rows.length - 1))
    RowLayout {
        Layout.fillWidth: true; spacing: 0
        Field {
            id: find
            Layout.fillWidth: true; Layout.preferredHeight: 32; hint: "Clipboard"; hintColor: "#ffffff"
            Component.onCompleted: forceActiveFocus()
            onTextEdited: page.choice = 0
            onAccepted: if (page.rows[page.choice]) page.chosen(page.rows[page.choice].clip)
            Keys.onEscapePressed: page.closed()
            Keys.onDownPressed: page.choice = Math.min(page.rows.length - 1, page.choice + 1)
            Keys.onUpPressed: page.choice = Math.max(0, page.choice - 1)
        }
        Glyph { visible: page.clips.length > 0; implicitWidth: 32; implicitHeight: 32; glyph: "\uf1f8"; onClicked: page.cleared() }
        Glyph { implicitWidth: 40; implicitHeight: 32; size: 14; glyph: "\uf00d"; idle: "#c4c4cc"; onClicked: page.closed() }
    }
    Caption { visible: page.rows.length === 0; Layout.bottomMargin: 6; text: page.clips.length ? "Nothing with these words" : "Nothing copied yet" }
    ListView {
        Layout.fillWidth: true; Layout.fillHeight: true; Layout.preferredHeight: contentHeight
        clip: true; boundsBehavior: Flickable.StopAtBounds; highlightMoveDuration: 0
        model: page.rows; currentIndex: page.choice
        delegate: Line {
            id: row
            required property var modelData
            required property int index
            readonly property bool picture: !!modelData.clip.image
            width: ListView.view.width; implicitHeight: picture ? 60 : 28; reserve: 26
            text: picture ? "" : modelData.text
            onClicked: page.chosen(modelData.clip)
            Icon { visible: row.picture; x: 8; y: 3; width: parent.width - 40; height: 54; fillMode: Image.PreserveAspectFit; horizontalAlignment: Image.AlignLeft; sourceSize.height: 108; asynchronous: true; source: visible ? "file://" + row.modelData.clip.image : "" }
            Glyph { visible: row.containsMouse || containsMouse; anchors { right: parent.right; verticalCenter: parent.verticalCenter } implicitWidth: 28; size: 11; glyph: "\uf00d"; idle: "#6b6b75"; onClicked: page.forgotten(row.modelData.clip) }
            Rectangle { z: -1; anchors.fill: parent; visible: row.index === page.choice; color: "#1b1b20"; Rectangle { width: 2; height: parent.height; color: "#ffffff" } }
        }
    }
}
