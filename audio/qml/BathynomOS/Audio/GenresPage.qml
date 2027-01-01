pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Audio

// All the genres.
CoverGrid {
    id: root

    entries: audio.browse.shown
    place: audio.browse.focus

    delegate: CoverCard {
        required property int index

        readonly property var genre: root.audio.edition, root.audio.genreAt(root.audio.shownAt(Browse.Genres, index))

        width: root.cardWidth
        metrics: root.metrics
        covers: genre.covers ?? []
        title: genre.name ?? ""
        subtitle: Words.albums(genre.count ?? 0)
        downloaded: genre.downloaded === true
        focused: root.lit && index === root.place
        onChosen: root.audio.touch(Touching.Cell, index, 0)
        onHeld: root.audio.hold(Touching.Cell, index, 0)
    }
}
