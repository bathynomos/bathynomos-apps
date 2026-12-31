pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Audio

// All the playlists.
CoverGrid {
    id: root

    entries: audio.browse.playlists
    place: audio.browse.focus

    delegate: CoverCard {
        required property int index

        readonly property var playlist: root.audio.edition, root.audio.playlistAt(index)

        width: root.cardWidth
        metrics: root.metrics
        covers: playlist.covers ?? []
        title: Words.playlist(playlist)
        subtitle: Words.songs(playlist.count ?? 0)
        downloaded: playlist.downloaded === true
        focused: root.lit && index === root.audio.browse.focus
        onChosen: root.audio.touch(Touching.Cell, index, 0)
        onHeld: root.audio.hold(Touching.Cell, index, 0)
    }
}
