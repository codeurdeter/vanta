import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Services.Mpris

// What is playing, browsers first: one line for each player, only while it plays and two minutes after a pause.
ColumnLayout {
    id: media
    signal opened(var player)
    spacing: 0
    readonly property var playing: Mpris.players.values.filter(p => p.isPlaying)
    property var last: null
    function browser(p) { return /chrom|firefox|mozilla/i.test(p.desktopEntry + p.identity + p.dbusName) }
    readonly property var shown: (playing.length ? playing : Mpris.players.values.filter(p => p === last)).slice().sort((a, b) => browser(b) - browser(a)).slice(0, 3)
    onPlayingChanged: { if (playing.length) { last = playing[0]; rest.stop() } else rest.restart() }
    Timer { id: rest; interval: 120000; onTriggered: media.last = null }
    visible: shown.length > 0
    Repeater {
        model: ScriptModel { values: media.shown }
        delegate: RowLayout {
            id: line
            required property var modelData
            Layout.fillWidth: true; spacing: 0
            Glyph { implicitWidth: 26; implicitHeight: 24; size: 11; glyph: line.modelData.isPlaying ? "\uf04c" : "\uf04b"; idle: "#c4c4cc"; onClicked: line.modelData.togglePlaying() }
            MouseArea {
                id: hit
                Layout.fillWidth: true; implicitHeight: 24; hoverEnabled: true
                onClicked: media.opened(line.modelData)
                Text {
                    anchors.fill: parent; leftPadding: 2; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; textFormat: Text.PlainText; font.pixelSize: 11
                    color: hit.containsMouse ? "#ffffff" : "#a5a5ae"
                    text: [line.modelData.trackTitle || line.modelData.identity, line.modelData.trackArtist].filter(Boolean).join(" · ")
                }
            }
            Glyph { visible: line.modelData.canGoNext; implicitWidth: 26; implicitHeight: 24; size: 11; glyph: "\uf051"; onClicked: line.modelData.next() }
        }
    }
}
