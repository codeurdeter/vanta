import QtQuick
import QtQuick.Effects

// Picture in shades of grey, like everything else in the bar.
Image {
    asynchronous: true
    layer.enabled: status === Image.Ready
    layer.effect: MultiEffect { saturation: -1; brightness: .08; contrast: .1 }
}
