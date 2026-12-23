import QtQuick
import "../parts"

// Questions to Claude and their answers, under the field they were typed in.
Flickable {
    id: view
    property var talk: null
    signal copied(string text)
    signal continued()
    signal linked(string url)
    clip: true; boundsBehavior: Flickable.StopAtBounds
    contentHeight: body.implicitHeight
    // Follows the answer while it is being written.
    onContentHeightChanged: if (talk && talk.busy) contentY = Math.max(0, contentHeight - height)
    Stack {
        id: body
        width: view.width
        Repeater {
            model: view.talk ? view.talk.turns : []
            delegate: Stack {
                id: turn
                required property var modelData
                required property int index
                readonly property bool last: index === view.talk.turns.length - 1
                Text { topPadding: 12; leftPadding: 12; rightPadding: 12; wrapMode: Text.Wrap; textFormat: Text.PlainText; text: turn.modelData.question; color: "#8b8b94"; font.pixelSize: 12 }
                Text {
                    topPadding: 4; bottomPadding: 8; leftPadding: 12; rightPadding: 12; wrapMode: Text.Wrap; lineHeight: 1.15
                    // Pictures are never fetched.
                    textFormat: Text.MarkdownText; text: turn.modelData.answer.replace(/!\[/g, "[") || (turn.last && view.talk.busy ? view.talk.doing : "")
                    color: turn.modelData.answer ? "#ffffff" : "#6b6b75"; linkColor: "#c4c4cc"; font.pixelSize: 14
                    onLinkActivated: link => view.linked(link)
                }
            }
        }
        Cells {
            visible: !!view.talk && !view.talk.busy
            Line { glyph: "\uf0c5"; text: "Copy"; onClicked: view.copied(view.talk.turns[view.talk.turns.length - 1].answer) }
            Line { visible: !!view.talk && view.talk.id !== ""; glyph: "\uf120"; text: "In a terminal"; onClicked: view.continued() }
        }
    }
}
