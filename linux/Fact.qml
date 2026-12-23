import QtQuick
import QtQuick.Layouts

// A name and its value on one quiet line; without a value it takes no room.
Item {
    property string name
    property string value
    visible: value !== ""
    Layout.fillWidth: true; implicitHeight: 22
    Text { x: 8; height: parent.height; verticalAlignment: Text.AlignVCenter; text: parent.name; color: "#77777f"; font.pixelSize: 11 }
    Text { anchors { right: parent.right; rightMargin: 8 } width: parent.width * .62; height: parent.height; horizontalAlignment: Text.AlignRight; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText; text: parent.value; color: "#d4d4da"; font { pixelSize: 11; features: ({tnum: 1}) } }
}
