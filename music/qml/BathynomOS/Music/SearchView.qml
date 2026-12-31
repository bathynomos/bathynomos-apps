pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// The search, which finds the artists and the albums side by side, and the songs one
// under the other.
SearchPage {
    id: root

    required property Music music

    readonly property Flickable scroller: results

    readonly property var search: music.search
    // The menu has the focus.
    readonly property bool away: music.browse.inMenu || Touch.used

    text: search.text
    typing: !away && !search.found
    key: search.key
    //: What can be looked for.
    placeholder: qsTr("Audiobook, artist, album or song")
    held: music.browse.leaf !== Browse.Nothing || music.onPlayer || music.typing
    nothing: text !== "" && results.count === 0
    onRetyped: text => music.lookFor(text)
    onTapped: key => music.touch(Touching.Letter, key, 0)

    function heading(about: int): string {
        switch (about) {
        case Found.Played:
            return qsTr("Continue listening");
        case Found.Downloaded:
            //: Albums that were copied from the server.
            return qsTr("Downloaded");
        case Found.Artists:
            return qsTr("Artists");
        case Found.Books:
            return qsTr("Audiobooks");
        case Found.Albums:
            return qsTr("Albums");
        case Found.Songs:
            return qsTr("Songs");
        default:
            return qsTr("Recently added");
        }
    }

    FocusList {
        id: results

        readonly property real cardWidth: root.metrics.upright ? root.metrics.rowCardWidth(260 * root.metrics.unit) : 208 * root.metrics.unit
        readonly property real cardsHeight: cardWidth + root.metrics.space3 + 2 * root.metrics.captionLine + root.metrics.space4
        readonly property real headingHeight: 66 * root.metrics.unit

        anchors.fill: parent
        anchors.topMargin: {
            if (root.headed)
                return root.metrics.space2;
            // Its first heading starts as high as the letters beside it.
            return Touch.typesOnSystem && root.metrics.upright ? 0 : -root.metrics.space3;
        }
        clip: true
        entries: root.search.rows
        place: root.search.row
        preferredHighlightBegin: 0
        preferredHighlightEnd: height

        delegate: Column {
            id: line

            required property int index

            readonly property var row: root.music.edition, root.search, root.music.foundAt(index)
            readonly property bool current: !root.away && root.search.found && index === root.search.row

            width: results.width

            RowHeading {
                width: parent.width
                height: results.headingHeight
                visible: line.row.about !== Found.Songs || line.row.first === true
                metrics: root.metrics
                text: root.heading(line.row.about)
            }

            Loader {
                width: parent.width
                active: line.row.about !== undefined
                sourceComponent: line.row.about === Found.Songs ? oneSong : cards
            }

            Component {
                id: cards

                CardRow {
                    id: found

                    readonly property bool round: line.row.about === Found.Artists
                    readonly property bool read: line.row.about === Found.Books

                    height: results.cardsHeight
                    cardWidth: results.cardWidth
                    metrics: root.metrics
                    entries: line.row.count ?? 0
                    place: line.row.column ?? 0

                    delegate: CoverCard {
                        required property int index

                        readonly property int place: root.search, root.music.placeFound(line.index, index)
                        readonly property var hit: root.music.edition, found.read ? root.music.bookAt(place) : found.round ? root.music.artistAt(place) : root.music.albumAt(place)

                        width: results.cardWidth
                        metrics: root.metrics
                        round: found.round
                        cover: hit.cover ?? ""
                        title: found.round ? hit.name ?? "" : Words.title(hit)
                        subtitle: found.round ? "" : Words.artist(hit)
                        downloaded: hit.downloaded === true
                        heard: hit.heard
                        icon: found.read ? "book-open-fill" : "music-notes-fill"
                        focused: line.current && index === found.place
                        onChosen: root.music.touch(Touching.Hit, line.index, index)
                        onHeld: root.music.hold(Touching.Hit, line.index, index)
                    }
                }
            }

            Component {
                // Not `song`, which each row has of its own.
                id: oneSong

                Item {
                    height: hit.height

                    SongRow {
                        id: hit

                        readonly property var album: root.music.edition, root.music.albumAt(line.row.album ?? -1)
                        readonly property var song: root.music.edition, root.music.song, root.music.songOf(line.row.album ?? -1, line.row.song ?? -1)

                        x: root.metrics.marginX - root.metrics.rowPadding
                        width: parent.width - 2 * x
                        metrics: root.metrics
                        cover: album.cover ?? ""
                        title: song.title ?? ""
                        about: [song.artist ?? Words.artist(album), album.title].filter(Boolean).join(" · ")
                        length: song.length ?? 0
                        playing: song.playing === true
                        downloaded: song.downloaded === true
                        focused: line.current
                        onChosen: root.music.touch(Touching.Hit, line.index, 0)
                        onAsked: root.music.hold(Touching.Hit, line.index, 0)
                    }
                }
            }
        }
    }
}
