import QtQuick
import QtQuick.Layouts
import Quickshell.Io
import Quickshell.Services.UPower
import "logic.js" as Logic

// Battery page: state, power mode, charge limit and what the battery says about itself.
ColumnLayout {
    id: page
    property var battery
    property bool unplugged
    signal back()
    spacing: 0
    readonly property var cell: UPower.devices.values.find(d => d.isLaptopBattery) || battery
    readonly property string folder: "/sys/class/power_supply/" + (cell && cell.nativePath || "BAT0") + "/"
    property var facts: ({})
    readonly property int limit: parseInt(facts.charge_control_end_threshold || "0")
    readonly property string state_: Logic.batteryState(unplugged, facts.status || "")
    readonly property real percent: battery ? battery.percentage * 100 : 0
    Process {
        id: read; running: true
        command: ["sh", "-c", 'cd "$1" && for f in status cycle_count voltage_now current_now power_now model_name manufacturer technology charge_control_start_threshold charge_control_end_threshold; do [ -r $f ] && printf "%s=%s\\n" $f "$(cat $f 2>/dev/null)"; done; [ -w charge_control_end_threshold ] && echo writable=1; true', "sh", page.folder]
        stdout: StdioCollector { onStreamFinished: { const f = {}; text.trim().split("\n").forEach(l => { const at = l.indexOf("="); f[l.slice(0, at)] = l.slice(at + 1).trim() }); page.facts = f } }
    }
    Timer { interval: 2000; running: true; repeat: true; onTriggered: if (!read.running) read.running = true }
    // The end goes up before the start and down after it, so that the pair is always valid.
    Process { id: setLimit; onExited: read.running = true }
    function choose(end) {
        const start = end >= 100 ? 95 : Math.max(50, end - 30)
        setLimit.command = ["sh", "-c", 'cd "$1" || exit; if [ "$3" -ge "$(cat charge_control_end_threshold)" ]; then echo "$3" > charge_control_end_threshold; echo "$2" > charge_control_start_threshold; else echo "$2" > charge_control_start_threshold; echo "$3" > charge_control_end_threshold; fi', "sh", folder, String(start), String(end)]
        setLimit.running = true
    }

    Line { Layout.fillWidth: true; glyph: "\uf053"; text: "Battery"; onClicked: page.back() }
    // The level itself, with the limit marked on it
    Item {
        Layout.fillWidth: true; Layout.topMargin: 4; implicitHeight: 46
        Text { x: 8; text: Math.round(page.percent) + " %"; color: "#ffffff"; font { pixelSize: 24; weight: Font.DemiBold; features: ({tnum: 1}) } }
        Text { anchors { right: parent.right; rightMargin: 8 } y: 9; color: page.state_ === "battery" ? "#77777f" : "#ffffff"; text: page.state_ === "charging" ? "\uf0e7" : page.state_ === "held" ? "\uf1e6" : ""; font { family: "Font Awesome 6 Free"; styleName: "Solid"; weight: Font.Black; pixelSize: 16 } }
        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 8; rightMargin: 8 } height: 6; color: "#26262d"
            Rectangle { width: parent.width * Math.min(1, page.percent / 100); height: parent.height; color: "#d4d4da" }
            Rectangle { visible: page.limit > 0 && page.limit < 100; x: Math.round(parent.width * page.limit / 100) - 1; y: -3; width: 2; height: 12; color: "#ffffff" }
        }
    }
    Text {
        Layout.fillWidth: true; Layout.topMargin: 6; Layout.bottomMargin: 6; leftPadding: 8; rightPadding: 8; wrapMode: Text.Wrap; color: "#a5a5ae"; font.pixelSize: 12
        readonly property string time: page.battery ? Logic.duration(page.unplugged ? page.battery.timeToEmpty : page.battery.timeToFull) : ""
        text: page.state_ === "charging" ? "Charging" + (time ? " · done in " + time : "")
            : page.state_ === "held" ? (page.limit && page.limit < 100 && page.percent < 99 ? "Plugged in · charging stops at " + page.limit + " %" : "Plugged in · full")
            : "On battery" + (time ? " · " + time + " left" : "")
    }
    Modes {}
    Caption { visible: page.limit > 0 && !!page.facts.writable; text: "Stop charging at" }
    RowLayout {
        visible: page.limit > 0 && !!page.facts.writable
        Layout.fillWidth: true; spacing: 0
        Repeater { model: [60, 80, 90, 100]; delegate: Line { required property int modelData; Layout.fillWidth: true; Layout.preferredWidth: 1; centered: true; text: modelData + " %"; on: page.limit === modelData; onClicked: page.choose(modelData) } }
    }
    Caption { text: "Details" }
    Fact { name: "Now"; value: page.cell && page.cell.energyCapacity > 0 ? page.cell.energy.toFixed(1) + " of " + page.cell.energyCapacity.toFixed(1) + " Wh" : "" }
    Fact { name: page.unplugged ? "Uses" : "Receives"; value: page.cell && Math.abs(page.cell.changeRate) > .05 ? Math.abs(page.cell.changeRate).toFixed(1) + " W" : "" }
    Fact { name: "Health"; value: page.cell && page.cell.healthSupported ? Math.round(page.cell.healthPercentage) + " % of its first capacity" : "" }
    Fact { name: "Charges again below"; value: page.limit > 0 && page.limit < 100 ? page.facts.charge_control_start_threshold + " %" : "" }
    Fact { name: "Charge cycles"; value: parseInt(page.facts.cycle_count) > 0 ? page.facts.cycle_count : "" }
    Fact { name: "Voltage"; value: page.facts.voltage_now ? (page.facts.voltage_now / 1e6).toFixed(2) + " V" : "" }
    Fact { name: "Model"; value: [page.facts.manufacturer, page.facts.model_name].filter(Boolean).join(" ") }
    Item { Layout.fillHeight: true }
}
