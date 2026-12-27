import QtQuick
import BathynomOS.Design

// What a finger touches is a little lighter, or a little darker where it is white.
Rectangle {
    required radius
    required property bool shown
    property bool overWhite: false

    anchors.fill: parent
    color: overWhite ? Qt.alpha(Tokens.textOnFocus, Tokens.strokeStrong.a) : Tokens.strokeStrong
    opacity: shown ? 1 : 0

    Behavior on opacity {
        NumberAnimation {
            duration: Tokens.durationFast
        }
    }
}
