import QtQuick

// Blocks under each other, over the whole width, with the same line between all of them.
Column {
    id: stack
    property real share: 1
    spacing: Px.gap
    onChildrenChanged: { for (let i = 0; i < children.length; i++) if (!(children[i] instanceof Repeater)) children[i].width = Qt.binding(() => stack.width) }
}
