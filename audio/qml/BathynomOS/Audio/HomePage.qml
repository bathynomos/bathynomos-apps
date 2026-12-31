pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What to go on listening to and what is new, or the podcasts. To a finger, an upright
// window tells of the first of them over the others.
RowsPage {
    id: root

    required property Audio audio

    // A Browse.Section, which has such rows.
    property int section: Browse.Home

    readonly property var browse: audio.browse
    readonly property var held: audio.edition, browse, audio.rowsOf(section)
    readonly property var told: leads ? (audio.edition, browse, audio.cardAt(section, 0, 0)) : held.featured

    function heading(about: int): string {
        switch (about) {
        case Browse.Played:
            //: The row of what is under way.
            return qsTr("Continue listening");
        case Browse.Downloaded:
            //: Albums that were copied from the server.
            return qsTr("Downloaded");
        case Browse.NewEpisodes:
            return qsTr("New episodes");
        case Browse.Followed:
            return qsTr("My podcasts");
        case Browse.AlbumArtists:
            return qsTr("Artists");
        default:
            return qsTr("Recently added");
        }
    }

    function nameOf(card: var): string {
        if (card.adds)
            return qsTr("Add a podcast");
        return card.name ?? Words.title(card);
    }

    function captionOf(card: var): string {
        if (card.podcast)
            return Words.unheard(card);
        return card.adds || card.name !== undefined ? "" : Words.artist(card);
    }

    // What the button of the page does.
    function leading(): string {
        if (told.adds)
            return qsTr("Add");
        const started = told.episode ? told.heard !== undefined : rowAt(0).about === Browse.Played;
        return started ? Words.resume(told) : qsTr("Listen");
    }

    function factsOf(card: var): string {
        if (card.name !== undefined)
            return Words.albums(card.count);
        return metrics.upright ? Words.brief(card) : Words.facts(card);
    }

    function iconOf(card: var): string {
        return card.adds ? "plus" : Words.icon(card);
    }

    focused: !browse.inMenu
    entries: held.rows
    place: held.row
    rowAt: index => {
        const row = (audio.edition, browse, audio.rowAt(section, index));
        return {
            about: row.about,
            heading: heading(row.about),
            count: row.count,
            column: audio.columnOf(section, index)
        };
    }
    item: ({
            name: nameOf(told),
            facts: factsOf(told),
            covers: told.cover ? [told.cover] : []
        })
    itemKey: `${item.name} ${item.facts}`
    coverIcon: iconOf(told)
    coverHeight: 470 * metrics.unit
    leads: metrics.upright && Touch.used
    tinted: true
    icon: Icons.path(told.adds ? "plus" : "play")
    label: leading()
    onChosen: audio.resume()
    onOpened: audio.touch(Touching.Card, 0, 0)
    onHeld: audio.hold(Touching.Card, 0, 0)
    cardWidth: metrics.upright ? metrics.rowCardWidth(330 * metrics.unit) : metrics.libraryTile
    coverShape: 1
    captioned: true

    card: CoverCard {
        required property int index

        readonly property int line: ListView.view?.line ?? 0
        readonly property int column: index + (ListView.view?.first ?? 0)
        readonly property var album: root.audio.edition, root.audio.cardAt(root.section, line, column)
        readonly property bool isArtist: album.name !== undefined

        width: ListView.view?.cardWidth ?? 0
        metrics: root.metrics
        cover: album.cover ?? ""
        round: isArtist
        title: root.nameOf(album)
        subtitle: root.metrics.upright ? root.captionOf(album) : ""
        downloaded: album.downloaded === true
        heard: album.heard
        icon: root.iconOf(album)
        focused: ListView.view?.lit === true && index === ListView.view.place
        onChosen: root.audio.touch(Touching.Card, line, column)
        onHeld: root.audio.hold(Touching.Card, line, column)
    }
}
