pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Music

// All the albums, or those of an artist.
CoverGrid {
    id: root

    // The place of the artist; -1 for all the albums.
    property int artist: -1

    readonly property var maker: music.edition, music.artistAt(artist)
    readonly property string name: maker.name ?? ""

    entries: artist >= 0 ? maker.count ?? 0 : music.browse.albums
    place: (artist >= 0 ? music.browse.card : music.browse.focus) ?? 0

    delegate: CoverCard {
        required property int index

        readonly property var album: root.music.edition, root.artist >= 0 ? root.music.albumOf(root.artist, index) : root.music.albumAt(index)

        width: root.cardWidth
        metrics: root.metrics
        cover: album.cover ?? ""
        title: Words.title(album)
        subtitle: root.artist >= 0 ? album.year ?? "" : Words.artist(album)
        downloaded: album.downloaded === true
        focused: !root.music.browse.inMenu && index === root.place
        onChosen: root.music.touch(Touching.Cell, index, 0)
        onHeld: root.music.hold(Touching.Cell, index, 0)
    }
}
