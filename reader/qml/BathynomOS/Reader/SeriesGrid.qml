import QtQuick
import BathynomOS.Kit
import BathynomOS.Reader

// The covers of series, in lines.
PageGrid {
    id: root

    required property Reader reader
    // As Reader has the grids.
    required property var view
    // A cover has the focus.
    required property bool focused
    // No page is over it.
    property bool seen: true
    // The one of the covers, among what a finger can choose on the page.
    property int row: 0

    // Which grid it is, and what has the focus: the cards follow these alone.
    readonly property int grid: view.place ?? 0
    readonly property int focusAt: view.focus ?? 0

    entries: view.count
    place: focusAt
    leftAt: view.leftAt ?? NaN
    onArranged: columns => {
        if (seen)
            reader.setColumns(columns);
    }
    // The page that was over it has as many as it needed.
    onSeenChanged: {
        if (seen)
            reader.setColumns(columns);
    }

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        CoverCard {
            width: root.cardWidth
            metrics: root.metrics
            card: root.reader.edition, root.reader.gridCardAt(root.grid, cell.index)
            focused: root.focused && !Touch.used && cell.index === root.focusAt
            title: card.title ?? ""
            subtitle: [card.server, card.signature].filter(Boolean).join(" · ")
            onChosen: {
                root.reader.leaveAt(cell.y - root.contentY);
                root.reader.choose(root.row, cell.index);
            }
        }
    }
}
