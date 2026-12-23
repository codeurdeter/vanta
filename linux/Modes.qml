import QtQuick
import Quickshell.Services.UPower

Cells {
    Repeater {
        model: [["Quiet", PowerProfile.PowerSaver], ["Balanced", PowerProfile.Balanced]].concat(PowerProfiles.hasPerformanceProfile ? [["Fast", PowerProfile.Performance]] : [])
        delegate: Line { required property var modelData; centered: true; text: modelData[0]; on: PowerProfiles.profile === modelData[1]; onClicked: PowerProfiles.profile = modelData[1] }
    }
}
