import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

ShellRoot {
    id: root
    property bool personal: Quickshell.env("VANTA_PERSONAL_PROFILE") === "1"
    property bool expanded: true
    property bool editing: false
    property bool online: false
    property bool polling: false
    property int kelvin: 6500
    property var tabs: []
    property var windows: []
    property int paneCount: new Set(tabs.map(t => t.windowId)).size
    property var status: ({})
    property string section: ""
    property string pendingPower: ""
    property var pins: []
    property var workspaces: []
    property int barWidth: 240
    property int revision: -1
    property bool settingsLoaded: false
    property string query: ""
    property var menuTab: null
    property var menuPin: null
    property string saveName: ""
    property string focusedAddress: ""
    property var apps: loadApps()
    function loadApps() {
        try { const a=JSON.parse(Quickshell.env("VANTA_APPS_JSON") || "[]"); return Array.isArray(a) ? a : [] } catch(e) { return [] }
    }
    function run(args) { Quickshell.execDetached(["env", "-u", "VANTA_UI_TOKEN"].concat(args)) }
    function isChrome(w) { return /^(google-chrome|google-chrome-stable)$/i.test(w.class || "") && !w.floating }
    function windowAction(op, address) {
        if (!/^0x[0-9a-f]+$/i.test(address || "")) return
        const call = op === "focus" ? "hl.dsp.focus" : "hl.dsp.window.close"
        run(["hyprctl", "eval", 'hl.dispatch(' + call + '({window="address:' + address + '"}))'])
    }
    function focusChrome() {
        if (online && tabs.length) request("/ui/command", "POST", {op:"focus_browser"}, function(x) {})
        else if (!windows.some(isChrome)) run([Quickshell.env("VANTA_CHROME_BIN") || "google-chrome-stable"])
    }
    function request(path, method, data, done) {
        const x = new XMLHttpRequest()
        x.open(method, "http://127.0.0.1:9999" + path)
        x.setRequestHeader("X-Vanta-UI", Quickshell.env("VANTA_UI_TOKEN"))
        if (method === "POST") x.setRequestHeader("Content-Type", "application/json")
        x.onreadystatechange = function() { if (x.readyState === XMLHttpRequest.DONE) done(x) }
        x.send(data === null ? null : JSON.stringify(data))
    }
    function refreshTabs() {
        if (polling) return
        polling = true
        request("/ui/events?since=" + revision, "GET", null, function(x) {
            polling = false
            try {
                if (x.status !== 200) throw Error("bridge")
                const s = JSON.parse(x.responseText)
                online = s.online
                revision = s.revision
                if (s.settings) {
                    if (JSON.stringify(pins) !== JSON.stringify(s.settings.pins || [])) pins = s.settings.pins || []
                    if (JSON.stringify(workspaces) !== JSON.stringify(s.settings.workspaces || [])) workspaces = s.settings.workspaces || []
                    barWidth = s.settings.width || 240
                    if (!settingsLoaded) { expanded = !s.settings.compact; settingsLoaded = true }
                }
                if (JSON.stringify(tabs) !== JSON.stringify(s.tabs)) tabs = s.tabs
                const active = tabs.find(t => t.active)
                if (active && !editing && !address.activeFocus) address.text = active.url || ""
            } catch(e) { online = false }
            eventRequest.restart()
        })
    }
    function send(op, data) {
        editing = false
        address.focus = false
        const payload = Object.assign({op:op}, data || {})
        request("/ui/command", "POST", payload, function(x) { if (x.status !== 200) online = false })
        // Chrome focuses the correct target window after the asynchronous command.
        if (!online && !windows.some(isChrome)) run([Quickshell.env("VANTA_CHROME_BIN") || "google-chrome-stable"])
    }
    function navigate(value) {
        let t = value.trim()
        if (!t) t = "chrome://newtab/"
        else if (!/^(https?:\/\/|chrome:\/\/)/i.test(t)) {
            t = /^[^\s/]+\.[^\s/]+(?:\/\S*)?$/.test(t) ? "https://" + t : "https://www.google.com/search?q=" + encodeURIComponent(t)
        }
        send("navigate_active", {url:t})
    }
    function matches(tab, pin) { return tab.url === pin.url }
    function pinIcon(p) { const t=pinTab(p); return favicon(t) }
    function favicon(t) {
        const u = t && t.favIconUrl || ""
        // Only accept embedded raster icons; no external image requests by the shell.
        return /^data:image\/(png|jpeg|webp|gif|x-icon|vnd.microsoft.icon);base64,/i.test(u) ? u : ""
    }
    function setting(op, data) {
        request("/ui/command", "POST", Object.assign({op:op},data||{}), function(x) {})
    }
    function pinTab(pin) { return tabs.find(t => matches(t, pin)) }
    function focusAddress() { expanded = true; editing = true; address.forceActiveFocus(); address.selectAll() }
    function toggle() { expanded = !expanded; editing = false; address.focus = false; if (!expanded) section = ""; setting("set_bar",{compact:!expanded}) }
    function night(k) { kelvin = k; run(k === 6500 ? ["hyprctl","hyprsunset","identity"] : ["hyprctl","hyprsunset","temperature",String(k)]) }
    function openSection(s) { expanded = true; section = section === s ? "" : s; pendingPower = "" }
    function record() {
        if (recorder.running) recorder.signal(2)
        else recorder.running = true
    }
    function power(action) {
        if (pendingPower !== action) { pendingPower = action; return }
        pendingPower = ""
        run(action === "hibernate" ? ["vanta-hibernate"] : ["systemctl",action])
    }
    Process { id: bridge; command: ["python3", Quickshell.env("VANTA_BRIDGE_SCRIPT")]; running: true }
    Process {
        id: windowPoll
        command: ["hyprctl", "-j", "clients"]
        stdout: StdioCollector { onStreamFinished: { try { const v = JSON.parse(text); if (JSON.stringify(v) !== JSON.stringify(root.windows)) root.windows = v } catch(e) {} } }
    }
    Process {
        id: statusPoll
        command: ["vanta-status"]
        stdout: StdioCollector { onStreamFinished: { try { root.status = JSON.parse(text) } catch(e) {} } }
    }
    Process { id: recorder; command: ["vanta-record"] }
    Timer { id: eventRequest; interval: root.online ? 50 : 1000; repeat: false; running: true; onTriggered: root.refreshTabs() }
    Socket {
        id: wmEvents
        path: Quickshell.env("XDG_RUNTIME_DIR") + "/hypr/" + Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") + "/.socket2.sock"
        connected: true
        parser: SplitParser { onRead: message => { if (/^(openwindow|closewindow|activewindowv2|movewindowv2|windowtitlev2|workspacev2|fullscreen|configreloaded)>>/.test(message)) wmDebounce.restart() } }
    }
    Timer { id: wmDebounce; interval: 45; repeat: false; onTriggered: { if (!windowPoll.running) windowPoll.running = true; else restart() } }
    Timer { interval: wmEvents.connected ? 30000 : 3000; running: true; repeat: true; triggeredOnStart: true; onTriggered: { if (!wmEvents.connected) wmEvents.connected = true; wmDebounce.restart() } }
    Timer { interval: 5000; running: root.personal; repeat: true; triggeredOnStart: true; onTriggered: { if (root.personal && !statusPoll.running) statusPoll.running = true } }
    IpcHandler {
        target: "vanta"
        function toggle(): void { root.toggle() }
        function url(): void { root.focusAddress() }
        function search(): void { root.expanded = true; root.section = "search"; root.editing = true; root.query = ""; searchField.forceActiveFocus() }
        function pane(): void { root.send("new_pane") }
        function merge(): void { root.send("merge_panes") }
        function night(): void { root.night(root.kelvin === 6500 ? 3000 : 6500) }
    }
    component Chip: Button {
        id: chip
        property bool selected: false
        property string tip: text
        implicitHeight: 29
        font.pixelSize: 12
        padding: 4
        background: Rectangle { radius: 5; color: chip.down || chip.hovered ? "#27272f" : chip.selected ? "#202529" : "#141418"; border.color: chip.selected ? "#22c55e" : "#27272f" }
        contentItem: Text { text: chip.text; color: "#f4f4f6"; font: chip.font; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        ToolTip.visible: hovered && tip !== ""
        ToolTip.text: tip
        ToolTip.delay: 450
    }
    PanelWindow {
        id: panel
        anchors { left: true; top: true; bottom: true }
        implicitWidth: root.expanded ? root.barWidth : 52
        exclusiveZone: implicitWidth
        color: "#0b0b0e"
        WlrLayershell.layer: WlrLayer.Top
        WlrLayershell.keyboardFocus: root.editing ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.OnDemand
        Menu {
            id: tabMenu
            MenuItem { text: "Épingler"; onTriggered: if(root.menuTab) root.setting("pin_tab",{id:root.menuTab.id}) }
            MenuItem { text: "Séparer"; onTriggered: if(root.menuTab) root.send("split_tab",{id:root.menuTab.id}) }
            MenuItem { text: "Dupliquer"; onTriggered: if(root.menuTab) root.send("duplicate_tab",{id:root.menuTab.id}) }
            MenuItem { text: root.menuTab && root.menuTab.muted ? "Rétablir le son" : "Couper le son"; onTriggered: if(root.menuTab) root.send("mute_tab",{id:root.menuTab.id}) }
            MenuItem { text: "Mettre en veille"; enabled: root.menuTab && !root.menuTab.paneActive && !root.menuTab.audible; onTriggered: root.send("discard_tab",{id:root.menuTab.id}) }
            MenuItem { text: "Fermer"; onTriggered: if(root.menuTab) root.send("close_tab",{id:root.menuTab.id}) }
        }
        Menu {
            id: pinMenu
            MenuItem { text: "Renommer"; onTriggered: { if(root.menuPin) { renameField.text=root.menuPin.name; root.openSection("rename"); root.editing=true; renameField.forceActiveFocus() } } }
            MenuItem { text: "Désépingler"; onTriggered: if(root.menuPin) root.setting("unpin",{pinId:root.menuPin.id}) }
            MenuItem { text: "Déplacer vers le début"; onTriggered: if(root.menuPin) root.setting("reorder_pin",{pinId:root.menuPin.id,index:0}) }
            MenuItem { text: "Ouvrir en mosaïque"; onTriggered: if(root.menuPin) {const t=root.pinTab(root.menuPin);if(t)root.send("split_tab",{id:t.id});else root.send("new_pane",{url:root.menuPin.url})} }
        }
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 4
            spacing: 3
            GridLayout {
                Layout.fillWidth: true
                columns: root.expanded ? 5 : 1
                rowSpacing: 2; columnSpacing: 2
                Repeater {
                    model: [["←","go_back"],["→","go_forward"],["↻","reload"],["+","create_tab"]]
                    delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData[0]; onClicked: root.send(modelData[1]) }
                }
                Chip { Layout.fillWidth: true; text: root.expanded ? "«" : "»"; onClicked: root.toggle() }
            }
            RowLayout {
                Layout.fillWidth: true
                visible: root.expanded
                Chip { Layout.fillWidth: true; text: "⊞ Nouveau panneau"; tip: "Ouvrir une nouvelle page en mosaïque"; onClicked: root.send("new_pane") }
                Chip { Layout.preferredWidth: 30; text: "⊟"; enabled: root.paneCount > 1; tip: "Regrouper les onglets Chrome"; onClicked: root.send("merge_panes") }
            }
            TextField {
                id: address
                visible: root.expanded
                Layout.fillWidth: true
                placeholderText: "URL / Recherche"
                color: "#f4f4f6"; placeholderTextColor: "#a1a1aa"; font.pixelSize: 12
                background: Rectangle { color: "#141418"; border.color: "#27272f"; radius: 5 }
                onActiveFocusChanged: if (activeFocus) root.editing = true
                onAccepted: root.navigate(text)
                Keys.onEscapePressed: { root.editing = false; focus = false; root.focusChrome() }
            }
            Chip { visible: !root.expanded; Layout.fillWidth: true; text: "⌕"; onClicked: root.focusAddress() }
            GridLayout {
                Layout.fillWidth: true
                columns: root.expanded ? Math.max(1, Math.floor(root.barWidth / 46)) : 1
                Repeater {
                    model: root.pins
                    delegate: Chip {
                        required property var modelData
                        Layout.fillWidth: true
                        text: (modelData.name || "?").slice(0,2)
                        tip: modelData.name + "\n" + modelData.url
                        selected: !!root.pinTab(modelData) && root.pinTab(modelData).active
                        onClicked: root.send("open_pin",{url:modelData.url})
                        TapHandler { acceptedButtons: Qt.RightButton; onTapped: { root.menuPin = modelData; pinMenu.popup() } }
                    }
                }
            }
            Text { visible: !root.online; Layout.fillWidth: true; text: root.expanded ? "Bridge hors ligne" : "⚠"; color: "#fbbf24"; font.pixelSize: 11 }
            ListView {
                id: tabScroll
                Layout.fillHeight: true
                Layout.fillWidth: true
                clip: true
                spacing: 3
                reuseItems: true
                cacheBuffer: 360
                model: root.tabs.filter(t => !root.pins.some(p => root.matches(t,p))).map(t => ({kind:"tab",value:t})).concat(root.windows.filter(w => !root.isChrome(w)).map(w => ({kind:"window",value:w})))
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                delegate: RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 2
                    Image {
                        visible: modelData.kind === "tab"
                        source: modelData.kind === "tab" ? root.favicon(modelData.value) : ""
                        Layout.preferredWidth: 16
                        Layout.preferredHeight: 16
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        sourceSize.width: 24
                        sourceSize.height: 24
                    }
                    Chip {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: modelData.kind === "tab"
                            ? (modelData.value.paneActive ? "▪ " : "") + (root.expanded ? (modelData.value.title || "Nouvel onglet") : (modelData.value.title || "?").slice(0,2)) + (modelData.value.muted ? " ♩" : modelData.value.audible ? " ♪" : "")
                            : (root.expanded ? (modelData.value.title || modelData.value.class || "?") : (modelData.value.title || modelData.value.class || "?").slice(0,2))
                        tip: modelData.kind === "tab" ? (modelData.value.title || "") + "\n" + (modelData.value.url || "") : (modelData.value.title || "")
                        selected: modelData.kind === "tab" && !!modelData.value.active
                        opacity: modelData.kind === "tab" && modelData.value.discarded ? 0.55 : 1
                        onClicked: {
                            if (modelData.kind === "tab") root.send("activate_tab",{id:modelData.value.id})
                            else root.windowAction("focus",modelData.value.address)
                        }
                        TapHandler {
                            acceptedButtons: Qt.MiddleButton
                            onTapped: {
                                if (modelData.kind === "tab") root.send("close_tab",{id:modelData.value.id})
                                else root.windowAction("close",modelData.value.address)
                            }
                        }
                        TapHandler {
                            acceptedButtons: Qt.RightButton
                            onTapped: if (modelData.kind === "tab") { root.menuTab = modelData.value; tabMenu.popup() }
                        }
                    }
                    Chip {
                        visible: modelData.kind === "window" && root.expanded
                        Layout.preferredWidth: 26
                        text: "×"
                        onClicked: root.windowAction("close",modelData.value.address)
                    }
                }
            }
            ScrollView {
                id: sectionScroll
                visible: root.expanded && root.section !== ""
                Layout.fillWidth: true; Layout.preferredHeight: Math.min(230, sectionContent.implicitHeight + 4)
                contentWidth: availableWidth; clip: true
                ColumnLayout {
                    id: sectionContent
                    width: sectionScroll.availableWidth; spacing: 3
                    TextField { id: searchField; visible: root.section === "search"; Layout.fillWidth: true; placeholderText: "Onglet, application, URL…"; text: root.query; onActiveFocusChanged: if(activeFocus) root.editing = true; onTextEdited: root.query = text; onAccepted: { root.navigate(text); root.section = "" } }
                    Repeater { model: root.section === "search" ? root.tabs.filter(t => ((t.title || "")+" "+(t.url||"")).toLowerCase().includes(root.query.toLowerCase())) : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData.title || modelData.url; onClicked: {root.send("activate_tab",{id:modelData.id});root.section=""} } }
                    Repeater { model: root.section === "search" ? root.apps.filter(a => a[0].toLowerCase().includes(root.query.toLowerCase())) : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData[0]; onClicked: {root.run([modelData[1]]);root.section=""} } }
                    TextField { id: renameField; visible: root.section === "rename"; Layout.fillWidth: true; placeholderText: "Nom de l’épingle"; onAccepted: { if(root.menuPin)root.setting("rename_pin",{pinId:root.menuPin.id,name:text});root.section="";root.editing=false;focus=false } }
                    TextField { id: workspaceName; visible: root.section === "workspaces"; Layout.fillWidth: true; placeholderText: "Nom du groupe de pages"; onActiveFocusChanged: if(activeFocus) root.editing = true }
                    Chip { visible: root.section === "workspaces"; Layout.fillWidth: true; text: "Enregistrer les pages"; onClicked: {root.setting("save_workspace",{name:workspaceName.text});workspaceName.clear();root.editing=false} }
                    Repeater { model: root.section === "workspaces" ? root.workspaces : []; delegate: RowLayout { required property var modelData; Layout.fillWidth: true; Chip { Layout.fillWidth: true; text: modelData.name; onClicked: root.send("restore_workspace",{name:modelData.name}) } Chip { text: "×"; onClicked: root.setting("delete_workspace",{name:modelData.name}) } } }
                    Slider { visible: root.section === "settings"; Layout.fillWidth: true; from: 180; to: 420; value: root.barWidth; onMoved: root.barWidth = Math.round(value); onPressedChanged: if (!pressed) root.setting("set_bar",{width:Math.round(value)}) }
                    Chip { visible: root.section === "settings"; Layout.fillWidth: true; text: "Restaurer le dernier onglet"; onClicked: root.send("undo_close") }
                    Repeater { model: root.section === "apps" ? root.apps : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData[0]; onClicked: root.run([modelData[1]]) } }
                    Repeater { model: root.section === "temperature" ? [6500,4000,3000,2400] : []; delegate: Chip { required property int modelData; Layout.fillWidth: true; text: modelData + " K"; selected: root.kelvin === modelData; onClicked: root.night(modelData) } }
                    Slider { visible: root.section === "temperature"; Layout.fillWidth: true; from: 2000; to: 6500; stepSize: 100; value: root.kelvin; onMoved: root.night(Math.round(value)) }
                    Repeater { model: root.section === "power" ? [["Silencieux","power-saver"],["Normal","balanced"],["Performance","performance"]] : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData[0]; selected: root.status.profile === modelData[1]; onClicked: root.run(["vanta-power","set",modelData[1]]) } }
                    Text { visible: root.section === "power"; Layout.fillWidth: true; color: "#a1a1aa"; wrapMode: Text.Wrap; text: "Temp: " + (root.status.temp || "?") + " m°C\nVentilateur: " + (root.status.fan || "?") + " RPM\nCPU: " + (root.status.freq || "?") + " kHz\nBatterie: " + (root.status.watts || "?") + " µW"; font.pixelSize: 11 }
                    Repeater { model: root.section === "capture" ? [["Écran complet","full"],["Zone","area"]] : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData[0]; onClicked: root.run(["vanta-shot",modelData[1]]) } }
                    Chip { visible: root.section === "capture"; Layout.fillWidth: true; text: recorder.running ? "Arrêter REC" : "Démarrer REC"; onClicked: root.record() }
                    Repeater { model: root.section === "network" ? [{label:"Wi-Fi (nmtui)",cmd:["foot","nmtui"]},{label:"Tailscale ON",cmd:["tailscale","up"]},{label:"Tailscale OFF",cmd:["tailscale","down"]},{label:"Remonter Drive",cmd:["systemctl","--user","restart","rclone-drive.service"]}] : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: modelData.label; onClicked: root.run(modelData.cmd) } }
                    Text { visible: root.section === "network"; Layout.fillWidth: true; color: "#a1a1aa"; font.pixelSize: 11; wrapMode: Text.Wrap; text: "Tailscale: " + (root.status.ip || "OFF") + "\nSSH: " + (root.status.ssh || "?") + "\nDrive: " + (root.status.drive ? "monté" : "non monté") }
                    Chip { visible: root.section === "audio"; Layout.fillWidth: true; text: root.status.muted ? "Réactiver le son" : "Muet"; onClicked: root.run(["wpctl","set-mute","@DEFAULT_AUDIO_SINK@","toggle"]) }
                    Text { visible: root.section === "audio"; color: "#f4f4f6"; text: "Volume" }
                    Slider { visible: root.section === "audio"; Layout.fillWidth: true; from: 0; to: 100; value: root.status.volume || 0; onPressedChanged: if (!pressed) root.run(["wpctl","set-volume","@DEFAULT_AUDIO_SINK@",Math.round(value)+"%"]); onMoved: if (!pressed) root.run(["wpctl","set-volume","@DEFAULT_AUDIO_SINK@",Math.round(value)+"%"]) }
                    Text { visible: root.section === "audio"; color: "#f4f4f6"; text: "Luminosité" }
                    Slider { visible: root.section === "audio"; Layout.fillWidth: true; from: 5; to: 100; value: root.status.brightness || 5; onPressedChanged: if (!pressed) root.run(["brightnessctl","set",Math.round(value)+"%"]); onMoved: if (!pressed) root.run(["brightnessctl","set",Math.round(value)+"%"]) }
                    Repeater { model: root.section === "shutdown" ? [["Hiberner","hibernate"],["Redémarrer","reboot"],["Éteindre","poweroff"]] : []; delegate: Chip { required property var modelData; Layout.fillWidth: true; text: root.pendingPower === modelData[1] ? "Confirmer ?" : modelData[0]; onClicked: root.power(modelData[1]) } }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                visible: root.expanded
                Chip { Layout.fillWidth: true; text: "⌕"; tip: "Rechercher"; onClicked: {root.openSection("search");root.editing = true;searchField.forceActiveFocus()} }
                Chip { Layout.fillWidth: true; text: "▤"; tip: "Groupes de pages"; onClicked: root.openSection("workspaces") }
                Chip { Layout.fillWidth: true; text: "⚙"; tip: "Réglages"; onClicked: root.openSection("settings") }
            }
            Chip { visible: root.personal; Layout.fillWidth: true; text: root.expanded ? "▦ Applications" : "▦"; onClicked: root.openSection("apps") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: root.expanded ? "☾ Écran jaune" : "☾"; selected: root.kelvin !== 6500; onClicked: root.night(root.kelvin === 6500 ? 3000 : 6500) }
            Chip { visible: root.personal; Layout.fillWidth: true; text: root.expanded ? "◐ Température" : "◐"; onClicked: root.openSection("temperature") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: ({"power-saver":"SIL","balanced":"NOR","performance":"PRF"})[root.status.profile] || "Énergie ?"; onClicked: root.openSection("power") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: recorder.running ? "● REC" : root.expanded ? "◉ Capture" : "◉"; selected: recorder.running; onClicked: root.openSection("capture") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: root.expanded ? "⌁ Réseau" : "⌁"; onClicked: root.openSection("network") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: root.expanded ? "♪ Audio" : "♪"; onClicked: root.openSection("audio") }
            Chip { visible: root.personal; Layout.fillWidth: true; text: "⏻ " + (root.status.battery || "?"); tip: root.status.batteryStatus || "Batterie"; onClicked: root.openSection("shutdown") }
            Text { visible: root.personal; Layout.alignment: Qt.AlignHCenter; text: root.status.clock || "--:--"; color: "#f4f4f6"; font.pixelSize: 13 }
        }
    }
}
