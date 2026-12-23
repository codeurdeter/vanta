import QtQuick
import QtQuick.Layouts
import Quickshell.Services.UPower

RowLayout {
    Layout.fillWidth: true; spacing: 0
    Repeater {
        model: [["Quiet", PowerProfile.PowerSaver], ["Balanced", PowerProfile.Balanced]].concat(PowerProfiles.hasPerformanceProfile ? [["Fast", PowerProfile.Performance]] : [])
        delegate: Line { required property var modelData; Layout.fillWidth: true; Layout.preferredWidth: 1; centered: true; text: modelData[0]; on: PowerProfiles.profile === modelData[1]; onClicked: PowerProfiles.profile = modelData[1] }
    }
}
