import QtQuick

// Divider between two areas. Like VS Code, it only shows after the pointer rests on it, so
// crossing from one window to the other never triggers it. Pressing it works at any time, before what is under it.
// Wide enough to be caught without aiming; the line it shows is where the two areas meet.
MouseArea {
    id: sash
    property bool vertical: true
    property bool ready: false
    // Also shown when the crossing it goes through is under the pointer.
    property bool lit: false
    // From its middle to that line.
    property real mark: 0
    hoverEnabled: true
    preventStealing: true
    cursorShape: !ready && !pressed ? Qt.ArrowCursor : vertical ? Qt.SizeHorCursor : Qt.SizeVerCursor
    onContainsMouseChanged: { ready = false; containsMouse ? rest.restart() : rest.stop() }
    Timer { id: rest; interval: 120; onTriggered: sash.ready = true }
    Rectangle { visible: sash.lit || sash.ready && !sash.pressed; anchors { centerIn: parent; horizontalCenterOffset: sash.vertical ? sash.mark : 0; verticalCenterOffset: sash.vertical ? 0 : sash.mark } width: sash.vertical ? 2 : parent.width; height: sash.vertical ? parent.height : 2; color: "#d4d4d8" }
}
