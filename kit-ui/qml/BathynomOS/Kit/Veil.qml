import QtQuick
import BathynomOS.Design

// What a finger touches is a little lighter, or a little darker where it is white:
// at once, then less and less from the moment the finger leaves.
Rectangle {
    id: root

    required radius
    required property bool shown
    property bool overWhite: false

    anchors.fill: parent
    color: overWhite ? Qt.alpha(Tokens.textOnFocus, Tokens.strokeStrong.a) : Tokens.strokeStrong
    opacity: 0

    states: State {
        name: "shown"
        when: root.shown

        PropertyChanges {
            root.opacity: 1
        }
    }
    transitions: Transition {
        from: "shown"

        NumberAnimation {
            property: "opacity"
            duration: Tokens.durationFast
        }
    }
}
