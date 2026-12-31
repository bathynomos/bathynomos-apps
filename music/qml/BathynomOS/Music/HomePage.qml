pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// What to go on listening to, and what is new.
RowsPage {
    id: root

    required property Music music

    readonly property var browse: music.browse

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
        const row = (music.edition, browse, music.rowAt(index));
        return {
            heading: heading(row.about),
            count: row.count,
            column: music.columnOf(index)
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
        readonly property var album: root.music.edition, root.music.cardAt(line, index)

        width: ListView.view?.cardWidth ?? 0
        metrics: root.metrics
        cover: album.cover ?? ""
        title: Words.title(album)
        subtitle: root.metrics.upright ? Words.artist(album) : ""
        downloaded: album.downloaded === true
        heard: album.heard
        icon: album.book ? "book-open-fill" : "music-notes-fill"
        focused: ListView.view?.lit === true && index === ListView.view.place
        onChosen: root.music.touch(Touching.Card, line, index)
        onHeld: root.music.hold(Touching.Card, line, index)
    }
}
