import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Opens the options of the row that it ends, for a finger.
Item {
    id: root

    required property Metrics metrics

    signal chosen

    width: visible ? 88 * metrics.unit : 0
    height: 88 * metrics.unit
    visible: Touch.used

    PathShape {
        anchors.centerIn: parent
        path: KitIcons.path("dots-three")
        drawingSize: Icons.viewBoxSize
        size: root.metrics.iconRow
        asynchronous: true
        color: Tokens.textSecondary
    }

    Tap {
        id: tap

        // Not the row under it.
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.chosen()
    }

    Veil {
        shown: tap.felt
        anchors.margins: 8 * root.metrics.unit
        radius: width / 2
    }
}
