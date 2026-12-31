pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Kit
import BathynomOS.Music

// All the songs, one under the other.
CoverGrid {
    id: root

    entries: music.browse.songs
    place: music.browse.focus
    lineHeight: 104 * metrics.unit

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        ListedSong {
            // Its words are where the covers of the other pages are.
            x: -root.metrics.rowPadding
            width: root.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            focused: root.lit && cell.index === root.place
            song: (root.music.edition, root.music.song, root.music.songAt(cell.index))
            onChosen: root.music.touch(Touching.Cell, cell.index, 0)
            onAsked: root.music.hold(Touching.Cell, cell.index, 0)
        }
    }
}
