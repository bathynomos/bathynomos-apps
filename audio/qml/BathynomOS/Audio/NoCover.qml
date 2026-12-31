import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Notes in place of a cover.
PathShape {
    anchors.centerIn: parent
    path: KitIcons.path("music-notes-fill")
    drawingSize: Icons.viewBoxSize
    size: parent.width / 3
    color: Tokens.textTertiary
}
