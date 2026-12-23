import QtQuick

// Divider between two areas. Like VS Code, it only shows after the pointer rests on it, so
// crossing from one window to the other never triggers it. Pressing it works at any time.
MouseArea {
    id: sash
    property bool vertical: true
    property bool ready: false
    hoverEnabled: true
    preventStealing: true
    cursorShape: !ready && !pressed ? Qt.ArrowCursor : vertical ? Qt.SizeHorCursor : Qt.SizeVerCursor
    onContainsMouseChanged: { ready = false; containsMouse ? rest.restart() : rest.stop() }
    Timer { id: rest; interval: 300; onTriggered: sash.ready = true }
    Rectangle { visible: sash.ready && !sash.pressed; anchors.centerIn: parent; width: sash.vertical ? 2 : parent.width; height: sash.vertical ? parent.height : 2; color: "#d4d4d8" }
}
