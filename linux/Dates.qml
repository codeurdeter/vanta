import QtQuick
import QtQuick.Layouts

// Date page: one text decides everything. Presets write it, the codes below explain it and add themselves.
ColumnLayout {
    id: page
    property string format
    property var write       // (format) => the date written that way
    signal closed()
    signal typing(bool on)
    signal chosen(string format)
    spacing: 0
    function use(text) { field.text = text; field.cursorPosition = text.length }
    Head { text: "Date and time"; onClosed: page.closed() }
    Text { Layout.fillWidth: true; Layout.topMargin: 6; Layout.bottomMargin: 8; leftPadding: 8; rightPadding: 8; text: page.write(field.text) || " "; textFormat: Text.PlainText; Layout.preferredHeight: 26; verticalAlignment: Text.AlignVCenter; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 9; elide: Text.ElideRight; color: "#ffffff"; font { pixelSize: 17; weight: Font.DemiBold; features: ({tnum: 1}) } }
    Field {
        id: field
        Layout.fillWidth: true; Layout.preferredHeight: 28; maximumLength: 80; hint: "Write codes from below"
        font.family: "monospace"
        Component.onCompleted: page.use(page.format)
        onActiveFocusChanged: page.typing(activeFocus)
        onTextChanged: if (text.trim() && text !== page.format) apply.restart()
        onAccepted: { apply.stop(); if (text.trim()) page.chosen(text.trim()); page.closed() }
        Keys.onEscapePressed: page.closed()
        Timer { id: apply; interval: 250; onTriggered: page.chosen(field.text.trim()) }
    }
    // From the shortest to the longest in each group.
    readonly property var groups: [
        ["Time", ["HH:mm", "HH:mm:ss", "h:mm AP", "h:mm:ss AP"]],
        ["Time and date", ["HH:mm  ddd d", "HH:mm  d MMM", "HH:mm  ddd d MMM", "HH:mm:ss  ddd d MMM", "h:mm AP  ddd d MMM", "HH:mm  ddd d MMM yyyy", "HH:mm  dddd d MMMM", "HH:mm  dddd d MMMM yyyy"]],
        ["In numbers", ["HH:mm  dd/MM", "HH:mm  ddd dd/MM", "HH:mm  dd/MM/yy", "HH:mm  dd/MM/yyyy", "HH:mm:ss  dd/MM", "HH:mm:ss  dd/MM/yyyy", "HH:mm  yyyy-MM-dd", "h:mm AP  MM/dd/yyyy"]],
        ["Date first", ["ddd d  HH:mm", "d MMM  HH:mm", "ddd d MMM  HH:mm", "dd/MM/yyyy  HH:mm", "dddd d MMMM  HH:mm", "yyyy-MM-dd  HH:mm"]],
        ["Date only", ["ddd d MMM", "dd/MM/yyyy", "dddd d MMMM", "d MMMM yyyy"]]
    ]
    Flickable {
        Layout.fillWidth: true; Layout.fillHeight: true; Layout.topMargin: 2; Layout.preferredHeight: body.implicitHeight
        clip: true; boundsBehavior: Flickable.StopAtBounds; contentHeight: body.implicitHeight
        ColumnLayout {
            id: body
            width: parent.width; spacing: 0
            Repeater {
                model: page.groups
                delegate: ColumnLayout {
                    id: group
                    required property var modelData
                    Layout.fillWidth: true; spacing: 0
                    Caption { text: group.modelData[0] }
                    GridLayout {
                        Layout.fillWidth: true; columns: 2; rowSpacing: 0; columnSpacing: 0; uniformCellWidths: true
                        Repeater {
                            model: group.modelData[1]
                            // Long ones take the whole line.
                            delegate: Line { required property string modelData; Layout.fillWidth: true; Layout.preferredWidth: 1; Layout.columnSpan: implicitWidth > page.width / 2 ? 2 : 1; implicitHeight: 22; text: page.write(modelData); on: field.text.trim() === modelData; onClicked: page.use(modelData) }
                        }
                    }
                }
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
        }
    }
}
