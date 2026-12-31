pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What to go on listening to, and what is new.
RowsPage {
    id: root

    required property Audio audio

    readonly property var browse: audio.browse

    function heading(about: int): string {
        switch (about) {
        case Browse.Played:
            //: The row of what is under way.
            return qsTr("Continue listening");
        case Browse.Downloaded:
            //: Albums that were copied from the server.
            return qsTr("Downloaded");
        default:
            return qsTr("Recently added");
        }
    }

    focused: !browse.inMenu
    entries: browse.rows
    place: browse.row
    rowAt: index => {
        const row = (audio.edition, browse, audio.rowAt(index));
        return {
            heading: heading(row.about),
            count: row.count,
            column: audio.columnOf(index)
        };
    }
    item: ({
            name: Words.title(browse.featured),
            facts: Words.facts(browse.featured)
        })
    itemKey: `${item.name} ${item.facts}`
    // There, no more is said than under each card.
    hasHead: false
    cardWidth: metrics.upright ? metrics.rowCardWidth(330 * metrics.unit) : metrics.libraryTile
    coverShape: 1
    captioned: true

    card: CoverCard {
        required property int index

        readonly property int line: ListView.view?.line ?? 0
        readonly property var album: root.audio.edition, root.audio.cardAt(line, index)

        width: ListView.view?.cardWidth ?? 0
        metrics: root.metrics
        cover: album.cover ?? ""
        title: Words.title(album)
        subtitle: root.metrics.upright ? Words.artist(album) : ""
        downloaded: album.downloaded === true
        heard: album.heard
        icon: album.book ? "book-open-fill" : "music-notes-fill"
        focused: ListView.view?.lit === true && index === ListView.view.place
        onChosen: root.audio.touch(Touching.Card, line, index)
        onHeld: root.audio.hold(Touching.Card, line, index)
    }
}
