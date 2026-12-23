import QtQuick
import Quickshell
import Quickshell.Io

// Requests to the compositor over its own socket, in order. Starting hyprctl for each one took
// about 6 ms; this takes about 0.1 ms.
Item {
    id: hypr
    property var waiting: []
    property var now: null
    function ask(text, done) { waiting.push({text: text, done: done || null}); next() }
    function next() {
        if (now || !waiting.length) return
        now = waiting.shift()
        late.restart()
        socket.connected = true
    }
    property string reply: ""
    function finish(ok) {
        const request = now, text = reply
        if (!request) return
        late.stop(); now = null; reply = ""
        if (request.done && ok) request.done(text)
        next()
    }
    Socket {
        id: socket
        path: Quickshell.env("XDG_RUNTIME_DIR") + "/hypr/" + Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") + "/.socket.sock"
        // The compositor hangs up after each answer: that is the end of the reply.
        onConnectedChanged: if (!connected) hypr.finish(true); else if (hypr.now) { write(hypr.now.text); flush() }
        parser: SplitParser { splitMarker: ""; onRead: data => hypr.reply += data }
    }
    Timer { id: late; interval: 1000; onTriggered: { socket.connected = false; hypr.finish(false) } }
}
