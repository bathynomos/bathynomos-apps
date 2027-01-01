import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Everything that one has of a medium.
CardGrid {
    id: root

    required property var held
    readonly property real scrolled: contentY - originY + topMargin

    entries: held.length
    place: 0
    coverShape: held[0]?.shape ?? 1
    topMargin: 170 * metrics.unit

    // The sizes follow the window a moment after it has turned.
    onCellHeightChanged: Qt.callLater(settle)
    onTopMarginChanged: Qt.callLater(settle)

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        TrialCard {
            width: root.cardWidth
            metrics: root.metrics
            entry: root.held[cell.index]
        }
    }
}
