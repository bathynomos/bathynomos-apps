pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Audio

// All the albums, or those of an artist.
CoverGrid {
    id: root

    // The place of the artist; -1 for all the albums.
    property int artist: -1

    readonly property var maker: audio.edition, audio.artistAt(artist)
    readonly property string name: maker.name ?? ""

    entries: artist >= 0 ? maker.count ?? 0 : audio.browse.shown
    place: (artist >= 0 ? audio.browse.card : audio.browse.focus) ?? 0

    delegate: CoverCard {
        required property int index

        readonly property var album: root.audio.edition, root.artist >= 0 ? root.audio.albumOf(root.artist, index) : root.audio.albumAt(root.audio.shownAt(Browse.Albums, index))

        width: root.cardWidth
        metrics: root.metrics
        cover: album.cover ?? ""
        title: Words.title(album)
        subtitle: root.artist >= 0 ? album.year ?? "" : Words.artist(album)
        downloaded: album.downloaded === true
        focused: root.lit && index === root.place
        onChosen: root.audio.touch(Touching.Cell, index, 0)
        onHeld: root.audio.hold(Touching.Cell, index, 0)
    }
}
