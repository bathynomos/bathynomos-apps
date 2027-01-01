import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// A panel that comes from the left, over the page.
Item {
    id: root

    required property WindowMetrics metrics
    required property var buttonLabels
    required property bool confirmsRight
    required property bool shown
    default property alias content: area.data

    signal closed

    enabled: shown
    opacity: shown ? 1 : 0
    visible: opacity > 0

    Behavior on opacity {
        id: fade

        NumberAnimation {
            duration: fade.targetValue > 0 ? Tokens.durationBase : Tokens.durationLeave
            easing.type: fade.targetValue > 0 ? Tokens.easingEnter : Tokens.easingExit
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim

        Tap {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.closed()
        }
    }

    Rectangle {
        x: root.shown || Motion.reduced ? 0 : -root.metrics.panelSlide
        width: root.metrics.overlayPanelWidth + SafeArea.left
        height: parent.height
        color: Tokens.bgOverlay

        // Nothing under it is touched.
        Tap {
            gesturePolicy: TapHandler.ReleaseWithinBounds
        }

        Behavior on x {
            enabled: !Motion.reduced

            SpringAnimation {
                spring: Tokens.panelSpring
                damping: Tokens.panelDamping
                epsilon: root.metrics.travelEpsilon
            }
        }

        // Behind the edge of the screen, for the spring to pass it.
        Rectangle {
            anchors.right: parent.left
            width: root.metrics.panelSlide
            height: parent.height
            color: parent.color
        }

        Item {
            id: area

            anchors.fill: parent
            anchors.leftMargin: SafeArea.left + root.metrics.panelPaddingX
            anchors.rightMargin: root.metrics.panelPaddingX
            anchors.topMargin: SafeArea.top + root.metrics.panelPaddingY
        }

        HintBar {
            x: SafeArea.left + root.metrics.panelPaddingX
            anchors.bottomMargin: root.metrics.marginBottom + SafeArea.bottom
            visible: !Touch.used
            metrics: root.metrics
            buttonLabels: root.buttonLabels
            confirmsRight: root.confirmsRight
            hints: [
                {
                    button: HintBar.Back,
                    label: qsTr("Back")
                },
                {
                    button: HintBar.Accept,
                    label: qsTr("Choose")
                }
            ]
        }
    }
}
