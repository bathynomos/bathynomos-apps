pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// A podcast and its episodes.
ItemPage {
    id: root

    required property Audio audio

    readonly property var browse: audio.browse
    readonly property int podcastAt: browse.podcast ?? -1
    readonly property var podcast: audio.edition, audio.podcastAt(podcastAt)
    // The one that the first button plays.
    readonly property var next: audio.edition, audio.episodeAt(browse.next ?? -1)

    // By their `Browse.Spot`, with what a finger touches.
    readonly property var buttons: [
        {
            spot: Browse.Listen,
            touched: Touching.Listen,
            icon: Icons.path("play"),
            label: next.heard !== undefined ? Words.resume(next) : qsTr("Listen")
        },
        ...(browse.downloadable === true ? [download.button] : []),
        {
            spot: Browse.Leave,
            touched: Touching.Leave,
            icon: Icons.path("check"),
            //: Under a button: the podcast is among those of the listener.
            label: qsTr("Added")
        }
    ]

    readonly property DownloadButton download: DownloadButton {
        browse: root.browse
        //: Said of the new episodes of a podcast.
        downloaded: qsTr("Downloaded")
        //: Copies the new episodes of a podcast.
        start: qsTr("Download new")
    }

    item: ({
            name: podcast.title ?? "",
            facts: Words.facts(podcast),
            covers: podcast.cover ? [podcast.cover] : [],
            summary: podcast.about ?? "",
            trouble: download.trouble
        })
    icon: "microphone-fill"
    actions: buttons
    action: buttons.findIndex(button => button.spot === browse.spot)
    onActions: browse.spot !== Browse.Song
    entries: podcast.count ?? 0
    place: browse.place ?? 0
    lineHeight: 104 * metrics.unit
    onChosen: index => audio.touch(buttons[index].touched, 0, 0)

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        SongRow {
            readonly property var episode: root.audio.edition, root.audio.song, root.audio.episodeOf(root.podcastAt, cell.index)

            // Its words are where those of the page are.
            x: -root.metrics.rowPadding
            width: cell.GridView.view.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            icon: root.icon
            cover: episode.cover ?? ""
            title: episode.title ?? ""
            about: Words.aired(episode)
            // Told with the day.
            length: 0
            playing: episode.playing === true
            downloaded: episode.downloaded === true
            opacity: episode.finished === true ? 0.55 : 1
            focused: root.browse.spot === Browse.Song && root.browse.song === cell.index
            onChosen: root.audio.touch(Touching.Song, cell.index, 0)
            onAsked: root.audio.hold(Touching.Song, cell.index, 0)
        }
    }
}
