import QtQuick
import BathynomOS.Design

// A finger that touches this, and nothing else: a pointer that nobody sees does
// not choose.
TapHandler {
    id: root

    // What it touches shows it: once it has stayed a little, as it may be about to
    // scroll. A shorter tap is only felt as it ends, for the veil to go from there.
    property bool felt: false

    acceptedDevices: PointerDevice.TouchScreen | PointerDevice.Stylus
    onPressedChanged: felt = false
    onTapped: {
        felt = true;
        felt = false;
    }

    readonly property Timer stay: Timer {
        interval: Tokens.durationFast
        running: root.pressed
        onTriggered: root.felt = true
    }
}
