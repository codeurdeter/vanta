import QtQuick

// A floating page: a flat block at the bottom of the bar, apart from the tabs.
// Bright while it is in front, dim while it is put away.
MouseArea {
    id: row
    property var item
    property string picture
    property bool expanded: true
    property bool pictured: true
    // The page at the bottom of the bar: nothing to keep in front, and it goes back up to the list.
    property bool low: false
    property string mark: ""
    signal toggled()
    signal kept()
    signal settled()
    signal closed()
    signal menu()
    implicitHeight: 32
    hoverEnabled: true
    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
    onClicked: mouse => mouse.button === Qt.LeftButton ? toggled() : mouse.button === Qt.MiddleButton ? closed() : menu()
    HoverHandler { id: over }
    Rectangle {
        anchors.fill: parent
        color: row.item.active ? "#2b2b33" : over.hovered ? "#26262d" : row.item.shown ? "#1c1c21" : "#131317"
    }
    Icon { id: face; visible: row.pictured && row.mark === ""; x: row.expanded ? 12 : 8; width: 16; height: 16; anchors.verticalCenter: parent.verticalCenter; sourceSize: Qt.size(32, 32); source: row.picture; opacity: row.item.shown || over.hovered ? 1 : .45 }
    Text { visible: row.pictured && (row.mark !== "" || face.status !== Image.Ready); x: face.x; width: 16; height: parent.height; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.mark || "\uf0ac"; color: row.mark ? "#ffffff" : "#6b6b75"; font { family: row.mark ? Qt.application.font.family : "Font Awesome 6 Free"; styleName: row.mark ? "" : "Solid"; weight: row.mark ? Font.Bold : Font.Black; pixelSize: 12 } }
    Text {
        visible: row.expanded
        anchors { left: parent.left; leftMargin: row.pictured ? 36 : 12; right: tools.left; top: parent.top; bottom: parent.bottom }
        verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText
        text: row.item.title; color: row.item.shown || over.hovered ? "#ffffff" : "#77777f"; font.pixelSize: 14
    }
    Row {
        id: tools
        visible: row.expanded
        anchors { right: parent.right; rightMargin: 4; top: parent.top; bottom: parent.bottom }
        Text { visible: !row.pictured && row.mark !== ""; width: 26; height: parent.height; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; text: row.mark; color: "#ffffff"; font { pixelSize: 14; weight: Font.Bold } }
        // The pin: stays over every page. The two windows: the sign of a floating page, and the way back to the list.
        Glyph { visible: !row.low && (over.hovered || row.item.kept); width: 26; height: parent.height; size: 12; glyph: "\uf08d"; on: !!row.item.kept; onClicked: row.kept() }
        Glyph { visible: row.low ? over.hovered : !row.item.born; width: 26; height: parent.height; size: 12; glyph: row.low ? "\uf062" : over.hovered ? "\uf2d0" : "\uf2d2"; idle: over.hovered ? "#c4c4cc" : row.item.shown ? "#c4c4cc" : "#55555e"; onClicked: row.settled() }
        Glyph { visible: (over.hovered || !!row.item.born || row.low) && !row.item.locked; width: 28; height: parent.height; size: 13; idle: "#c4c4cc"; glyph: "\uf00d"; onClicked: row.closed() }
    }
}
