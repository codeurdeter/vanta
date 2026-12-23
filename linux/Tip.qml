pragma Singleton
import QtQuick
import Quickshell

// One shared label shown beside the bar for icon-only controls.
Singleton {
    id: root
    property string text: ""
    property real at: 0
    property string pending: ""
    property var owner: null
    function show(label, item) { owner = item; pending = label; at = item.mapToItem(null, 0, item.height / 2 - 12).y; wait.restart() }
    function hide(item) { if (owner !== item) return; owner = null; wait.stop(); text = "" }
    Timer { id: wait; interval: 350; onTriggered: root.text = root.pending }
}
