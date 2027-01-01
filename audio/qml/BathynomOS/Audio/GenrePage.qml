pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// A genre and its albums.
SongsPage {
    id: root

    readonly property int genreAt: browse.genre ?? -1
    readonly property var genre: audio.edition, audio.genreAt(genreAt)

    item: ({
            name: genre.name ?? "",
            facts: [Words.albums(genre.count ?? 0), Words.songs(genre.songs ?? 0)].filter(Boolean).join(" · "),
            covers: genre.covers ?? [],
            trouble: download.trouble
        })
    //: Said of a genre.
    downloaded: qsTr("Downloaded")
    ordered: false
    entries: genre.count ?? 0
    lineHeight: 0
    coverShape: 1
    leastWidth: metrics.upright ? 300 * metrics.unit : metrics.libraryTile
    onArranged: columns => audio.setColumns(columns)

    delegate: CoverCard {
        required property int index

        readonly property var album: root.audio.edition, root.audio.albumOfGenre(root.genreAt, index)

        width: GridView.view.cardWidth
        metrics: root.metrics
        cover: album.cover ?? ""
        title: Words.title(album)
        subtitle: Words.artist(album)
        downloaded: album.downloaded === true
        focused: root.browse.spot === Browse.Song && root.browse.song === index
        onChosen: root.audio.touch(Touching.Song, index, 0)
        onHeld: root.audio.hold(Touching.Song, index, 0)
    }
}
