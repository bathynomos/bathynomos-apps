import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Closes the application, for a finger: at the end of the line of the title of the
// settings, where a stray touch does not find it. Android has a gesture for it.
PillButton {
    id: root

    signal chosen

    visible: Touch.used && Qt.platform.os !== "android"
    //: Closes the application.
    text: qsTr("Quit")

    Tap {
        id: tap

        onTapped: root.chosen()
    }

    Veil {
        shown: tap.felt
        radius: root.radius
    }
}
