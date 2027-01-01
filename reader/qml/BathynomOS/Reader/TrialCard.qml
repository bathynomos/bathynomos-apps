import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// A cover with its own shape, its name under it, and how far one is in it.
Item {
    id: root

    required property WindowMetrics metrics
    // `name`, `by`, `picture`, `shape` (its height for its width) and `reached`.
    required property var entry
    property real coverHeight: width * entry.shape
    // How wide its picture is read, as a part of the short side of the screen: the same
    // whichever way the screen is turned, so that turning it reads nothing again.
    property real share: 0.3

    height: coverHeight + metrics.space3 + 2 * metrics.captionLine

    Rounded {
        width: parent.width
        height: root.coverHeight
        radius: root.metrics.radiusMedium

        Rectangle {
            anchors.fill: parent
            color: Tokens.bgElevated
        }

        Image {
            id: picture

            anchors.fill: parent
            source: `qrc:/qt/qml/BathynomOS/Reader/trial/${root.entry.picture}.jpg#${root.entry.key}`
            sourceSize.width: Math.ceil(root.share * Math.min(Screen.width, Screen.height) * Screen.devicePixelRatio)
            asynchronous: true
            fillMode: Image.PreserveAspectCrop
            opacity: status === Image.Ready ? 1 : 0

            Behavior on opacity {
                NumberAnimation {
                    duration: Tokens.durationFast
                }
            }
        }

        ProgressLine {
            anchors.bottom: parent.bottom
            width: parent.width
            height: root.metrics.space2
            visible: root.entry.reached > 0
            progress: root.entry.reached
        }

        Veil {
            shown: tap.felt
            radius: 0
        }
    }

    Tap {
        id: tap
    }

    UiText {
        y: root.coverHeight + root.metrics.space3
        width: parent.width
        elide: Text.ElideRight
        metrics: root.metrics
        textStyle: UiText.Caption
        text: root.entry.name
    }

    UiText {
        y: root.coverHeight + root.metrics.space3 + root.metrics.captionLine
        width: parent.width
        elide: Text.ElideRight
        color: Tokens.textSecondary
        metrics: root.metrics
        textStyle: UiText.Caption
        text: root.entry.by
    }
}
