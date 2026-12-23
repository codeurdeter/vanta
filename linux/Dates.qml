import QtQuick
import QtQuick.Layouts

// Date page: one text decides everything. Presets write it, the codes below explain it and add themselves.
ColumnLayout {
    id: page
    property string format
    property var write       // (format) => the date written that way
    signal back()
    signal typing(bool on)
    signal chosen(string format)
    spacing: 0
    function use(text) { field.text = text; field.cursorPosition = text.length }
    Line { Layout.fillWidth: true; glyph: "\uf053"; text: "Date and time"; onClicked: page.back() }
    Text { Layout.fillWidth: true; Layout.topMargin: 6; Layout.bottomMargin: 8; leftPadding: 8; rightPadding: 8; text: page.write(field.text) || " "; textFormat: Text.PlainText; Layout.preferredHeight: 26; verticalAlignment: Text.AlignVCenter; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 9; elide: Text.ElideRight; color: "#ffffff"; font { pixelSize: 17; weight: Font.DemiBold; features: ({tnum: 1}) } }
    Field {
        id: field
        Layout.fillWidth: true; Layout.preferredHeight: 28; maximumLength: 80; hint: "Write codes from below"
        font.family: "monospace"
        Component.onCompleted: page.use(page.format)
        onActiveFocusChanged: page.typing(activeFocus)
        onTextChanged: if (text.trim() && text !== page.format) apply.restart()
        onAccepted: { apply.stop(); if (text.trim()) page.chosen(text.trim()); page.back() }
        Keys.onEscapePressed: page.back()
        Timer { id: apply; interval: 250; onTriggered: page.chosen(field.text.trim()) }
    }
    Caption { text: "Presets" }
    Repeater {
        model: ["ddd d MMM HH:mm", "HH:mm", "dddd d MMMM", "dd/MM/yyyy HH:mm", "yyyy-MM-dd HH:mm:ss", "ddd h:mm AP"]
        delegate: Line { required property string modelData; Layout.fillWidth: true; implicitHeight: 24; text: page.write(modelData); on: field.text.trim() === modelData; onClicked: page.use(modelData) }
    }
    Caption { text: "Codes · click to add" }
    GridLayout {
        Layout.fillWidth: true; columns: 2; rowSpacing: 0; columnSpacing: 0; uniformCellWidths: true
        Repeater {
            model: ["d", "dd", "ddd", "dddd", "M", "MM", "MMM", "MMMM", "yy", "yyyy", "HH", "h AP", "mm", "ss"]
            delegate: MouseArea {
                id: code
                required property string modelData
                Layout.fillWidth: true; implicitHeight: 21; hoverEnabled: true
                // After a letter a space is needed, or two codes would be read as one.
                onClicked: { const at = field.cursorPosition, before = field.text.slice(0, at); field.insert(at, (/[A-Za-z]$/.test(before) ? " " : "") + modelData) }
                Text { x: 8; height: parent.height; verticalAlignment: Text.AlignVCenter; text: code.modelData; color: code.containsMouse ? "#ffffff" : "#d4d4da"; font { family: "monospace"; pixelSize: 11 } }
                Text { x: 50; width: parent.width - x - 4; height: parent.height; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; text: page.write(code.modelData); color: "#77777f"; font.pixelSize: 11 }
            }
        }
    }
    Text { Layout.fillWidth: true; Layout.topMargin: 6; leftPadding: 8; rightPadding: 8; wrapMode: Text.Wrap; color: "#77777f"; font.pixelSize: 11; textFormat: Text.PlainText; text: "Spaces and : / - , stay as typed. Put words between quotes: 'week' d" }
    Item { Layout.fillHeight: true }
}
