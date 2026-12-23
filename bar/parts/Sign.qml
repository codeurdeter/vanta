import QtQuick

// An icon, by its name in Signs.qml. All of them are drawn with the same thin line: only size and colour change.
Text {
    property string name
    property int size: 18
    text: Signs.at[name] || ""
    textFormat: Text.PlainText; renderType: Text.NativeRendering
    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
    font { family: Signs.family; pixelSize: size }
}
