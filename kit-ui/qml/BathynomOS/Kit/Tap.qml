import QtQuick
import BathynomOS.Design

// A finger that touches this, and nothing else: a pointer that nobody sees does
// not choose.
TapHandler {
    id: root

    // What it touches shows it: once it has stayed a little, as it may be about to
    // scroll, or for a moment after a shorter tap.
    readonly property bool felt: stayed || answer.running
    property bool stayed: false

    acceptedDevices: PointerDevice.TouchScreen | PointerDevice.Stylus
    onPressedChanged: stayed = false
    onTapped: answer.restart()

    readonly property Timer stay: Timer {
        interval: Tokens.durationFast
        running: root.pressed
        onTriggered: root.stayed = true
    }

    readonly property Timer answer: Timer {
        interval: Tokens.durationFast
    }
}
