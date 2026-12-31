pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// A playlist and its songs.
SongsPage {
    id: root

    readonly property int playlistAt: browse.playlist ?? -1
    readonly property var playlist: audio.edition, audio.playlistAt(playlistAt)

    item: ({
            name: Words.playlist(playlist),
            facts: Words.about(playlist),
            covers: playlist.covers ?? [],
            trouble: download.trouble
        })
    //: Said of a playlist.
    downloaded: qsTr("Downloaded")
    entries: playlist.count ?? 0
    lineHeight: 104 * metrics.unit

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        ListedSong {
            song: (root.audio.edition, root.audio.song, root.audio.listedAt(root.playlistAt, cell.index))

            // Its words are where those of the page are.
            x: -root.metrics.rowPadding
            width: cell.GridView.view.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            focused: root.browse.spot === Browse.Song && root.browse.song === cell.index
            onChosen: root.audio.touch(Touching.Song, cell.index, 0)
            onAsked: root.audio.hold(Touching.Song, cell.index, 0)
        }
    }
}
