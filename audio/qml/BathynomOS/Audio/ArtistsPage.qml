pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Audio

// All the artists.
CoverGrid {
    id: root

    entries: audio.browse.shown
    place: audio.browse.focus

    delegate: CoverCard {
        required property int index

        readonly property var artist: root.audio.edition, root.audio.artistAt(root.audio.shownAt(Browse.Artists, index))

        width: root.cardWidth
        metrics: root.metrics
        round: true
        cover: artist.cover ?? ""
        title: artist.name ?? ""
        subtitle: Words.albums(artist.count ?? 0)
        downloaded: artist.downloaded === true
        focused: root.lit && index === root.audio.browse.focus
        onChosen: root.audio.touch(Touching.Cell, index, 0)
        onHeld: root.audio.hold(Touching.Cell, index, 0)
    }
}
