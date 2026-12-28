import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// A picture with round corners, and a ring around it while it has the focus.
CardPicture {
    id: root

    required property bool focused
    // It shows that a finger presses it.
    property bool touched: false

    readonly property bool lit: focused && !Touch.used

    transform: Lift {
        target: root
        focused: root.lit
        focusScale: Tokens.tileFocusScale
    }

    // Over what is written on it too.
    Veil {
        z: 1
        shown: root.touched
        radius: 0
    }

    // Outside of what the corners cut.
    FocusRing {
        parent: root
        visible: root.lit
        metrics: root.metrics
        targetRadius: root.radius
    }
}
