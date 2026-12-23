import QtQuick
import QtQuick.Effects

// Picture in shades of grey, like everything else in the bar.
Image {
    asynchronous: true
    // Not tied to the loading: when the screen scale changes, pictures load again, and an effect removed at that
    // moment brings the whole bar down (Qt is still walking through its items).
    layer.enabled: String(source) !== ""
    layer.effect: MultiEffect { saturation: -1; brightness: .08; contrast: .1 }
}
