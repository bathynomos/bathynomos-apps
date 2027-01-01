import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// What can be done with a page of the music: an icon, and how it is now.
Rectangle {
    id: root

    required property WindowMetrics metrics
    // Of KitIcons.
    required property string icon
    property string text
    required property bool focused
    // It changes what the page shows.
    property bool on: false
    // It opens a list.
    property bool opens: false

    readonly property bool lit: Touch.used ? on : focused
    readonly property color ink: lit ? Tokens.textOnFocus : Tokens.textPrimary

    signal chosen

    component Drawing: PathShape {
        anchors.verticalCenter: parent.verticalCenter
        drawingSize: Icons.viewBoxSize
        color: root.ink
    }

    implicitWidth: text === "" ? implicitHeight : inside.implicitWidth + 2 * 28 * metrics.unit
    implicitHeight: (metrics.upright ? 80 : 60) * metrics.unit
    radius: height / 2
    color: {
        if (lit)
            return Tokens.focusFill;
        return on ? Tokens.strokeStrong : Tokens.bgElevated;
    }

    Tap {
        id: tap

        margin: Math.max(0, (root.metrics.leastTouch - root.height) / 2)
        gesturePolicy: TapHandler.DragThreshold
        onTapped: root.chosen()
    }

    Veil {
        shown: tap.felt
        radius: root.radius
    }

    Row {
        id: inside

        anchors.centerIn: parent
        height: parent.height
        spacing: root.metrics.space2

        Drawing {
            path: KitIcons.path(root.icon)
            size: 36 * root.metrics.unit
        }

        UiText {
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, 420 * root.metrics.unit)
            visible: text !== ""
            metrics: root.metrics
            textStyle: UiText.Label
            color: root.ink
            elide: Text.ElideRight
            text: root.text
        }

        Drawing {
            visible: root.opens
            path: KitIcons.path("caret-down")
            size: 26 * root.metrics.unit
        }
    }
}
