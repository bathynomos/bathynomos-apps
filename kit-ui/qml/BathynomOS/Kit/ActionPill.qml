import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// An entry of a list that stands on its own: white while it has the focus.
Rectangle {
    id: root

    required property WindowMetrics metrics
    // Path data; empty for none.
    property string icon
    required property string label
    // At its end.
    property string value
    required property bool focused
    // What is beside the list is about it.
    property bool current
    // There, a finger does nothing more than this.
    property bool overFilm: false
    // What one comes for: a finger, which has no focus, sees it first.
    property bool primary: false
    // How far around it a finger may be, where nothing else is.
    property real reach: metrics.touchReach(height)

    // In the middle of a button that is wider than what it says.
    property bool centered: false

    readonly property bool lit: Touch.used ? primary : focused

    readonly property real padding: metrics.rowPadding

    signal tapped

    implicitWidth: Math.ceil(name.x + name.implicitWidth + 2 * padding)
    // A finger needs more of a small window.
    implicitHeight: (metrics.upright ? 88 : 72) * metrics.unit
    radius: height / 2
    transform: Lift {
        target: root
        focused: root.lit
    }
    color: {
        if (lit)
            return Tokens.focusFill;
        return current ? Tokens.bgElevated : "transparent";
    }

    Tap {
        id: tap

        margin: root.reach
        gesturePolicy: root.overFilm ? TapHandler.ReleaseWithinBounds : TapHandler.DragThreshold
        onTapped: root.tapped()
    }

    Veil {
        shown: tap.felt
        overWhite: root.lit
        radius: root.radius
    }

    component Label: UiText {
        anchors.verticalCenter: parent.verticalCenter
        color: root.lit ? Tokens.textOnFocus : root.current ? Tokens.textPrimary : Tokens.textSecondary
        metrics: root.metrics
        textStyle: UiText.Body
    }

    Row {
        id: content

        x: root.centered ? (parent.width - width) / 2 : root.padding
        height: parent.height
        spacing: root.metrics.iconGap

        PathShape {
            anchors.verticalCenter: parent.verticalCenter
            visible: root.icon !== ""
            path: root.icon
            drawingSize: Icons.viewBoxSize
            size: 38 * root.metrics.unit
            color: name.color
        }

        Label {
            id: name

            width: Math.min(implicitWidth, root.width - 2 * root.padding - x - (root.value !== "" ? end.width + root.metrics.space3 : 0))
            elide: Text.ElideRight
            text: root.label
        }
    }

    Label {
        id: end

        anchors.right: parent.right
        anchors.rightMargin: root.padding
        text: root.value
        color: root.lit ? Tokens.textOnFocus : Tokens.textSecondary
        textStyle: UiText.Caption
    }
}
