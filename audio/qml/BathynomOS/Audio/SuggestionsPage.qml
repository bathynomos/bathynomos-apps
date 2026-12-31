pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// The podcasts that were found, for the listener to add one.
CoverGrid {
    id: root

    //: A list of podcasts that were found.
    readonly property string name: qsTr("Add a podcast")

    entries: audio.browse.suggestions ?? 0
    place: audio.browse.card ?? 0
    lineHeight: 104 * metrics.unit

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        SongRow {
            readonly property var podcast: root.audio.edition, root.audio.browse, root.audio.suggestedAt(cell.index)

            // Its words are where the title of the page is.
            x: -root.metrics.rowPadding
            width: root.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            icon: "microphone-fill"
            cover: podcast.cover ?? ""
            title: podcast.title ?? ""
            about: podcast.waiting === true ? qsTr("Adding…") : podcast.artist ?? ""
            length: 0
            focused: root.lit && cell.index === root.place
            onChosen: root.audio.touch(Touching.Cell, cell.index, 0)
        }
    }
}
