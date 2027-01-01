import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// An icon of KitIcons in place of a cover.
PathShape {
    property string icon: "music-notes-fill"

    anchors.centerIn: parent
    path: KitIcons.path(icon)
    drawingSize: Icons.viewBoxSize
    size: parent.width / 3
    asynchronous: true
    color: Tokens.textTertiary
}
