pragma Singleton
import QtQuick
import Quickshell

// Sizes in whole pixels of the screen, whatever its zoom: otherwise lines that should be equal are not.
Singleton {
    property real dpr: 1
    // The line between two blocks.
    property real gap: 1
    function at(v) { return Math.round(v * dpr) / dpr }
}
