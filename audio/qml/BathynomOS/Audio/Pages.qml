pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What there is to play: the pages of the menu, and those that are open over them.
Navigation {
    id: root

    required property Audio audio
    // What the song that plays takes over the bottom of each page, in an upright
    // window.
    required property real barHeight

    readonly property var browse: audio.browse
    readonly property bool onMenu: browse.leaf === Browse.Nothing
    // What the menu takes at the bottom of the page that is seen.
    readonly property real menuHeight: onMenu ? menu.footHeight : 0
    // There is nothing on the home.
    readonly property bool empty: browse.pages === 0 && browse.section === Browse.Home
    // All that can bring some music has answered.
    readonly property bool settled: audio.ready && !audio.awaitingServer

    // What the hints take at the bottom of an upright window.
    readonly property real hintsRoom: metrics.upright && !Touch.used ? 100 * metrics.unit : 0

    // What a page leaves at its bottom, over what the menu takes there.
    function footOver(menuHeight: real): real {
        if (!metrics.upright)
            return 110 * metrics.unit;
        return menuHeight + barHeight + hintsRoom + metrics.space5;
    }

    function kind(): string {
        switch (browse.leaf) {
        case Browse.Artist:
            return "artist";
        case Browse.Album:
            return "album";
        case Browse.Genre:
            return "genre";
        case Browse.Kept:
            return "kept";
        case Browse.Book:
            return "book";
        case Browse.Podcast:
            return "podcast";
        case Browse.Suggestions:
            return "suggestions";
        default:
            return "playlist";
        }
    }

    above: onMenu ? "" : `${kind()} ${browse.depth}`
    kinds: ({
            artist: artist,
            album: album,
            genre: genre,
            playlist: playlist,
            kept: kept,
            book: book,
            podcast: podcast,
            suggestions: suggestions
        })
    onBackChosen: audio.goBack()

    Section {
        id: home

        page: Browse.Home
        content: HomePage {
            overHeight: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Section {
        id: books

        page: Browse.Books
        content: BooksPage {
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Section {
        id: podcasts

        page: Browse.Podcasts
        always: true
        content: HomePage {
            section: Browse.Podcasts
            overHeight: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Part {
        tab: Browse.Albums
        content: AlbumsPage {
            barEnd: tabs.endOf(Browse.Albums)
            headHeight: root.metrics.space4
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Part {
        tab: Browse.Artists
        content: ArtistsPage {
            barEnd: tabs.endOf(Browse.Artists)
            headHeight: root.metrics.space4
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Part {
        tab: Browse.Songs
        content: AllSongsPage {
            barEnd: tabs.endOf(Browse.Songs)
            headHeight: root.metrics.space4
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Part {
        tab: Browse.Genres
        content: GenresPage {
            barEnd: tabs.endOf(Browse.Genres)
            headHeight: root.metrics.space4
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Part {
        tab: Browse.Playlists
        content: PlaylistsPage {
            barEnd: tabs.endOf(Browse.Playlists)
            headHeight: root.metrics.space4
            footRoom: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    MusicTabs {
        id: tabs

        y: (root.metrics.upright ? 146 : 134) * root.metrics.unit
        width: parent.width
        visible: root.browse.pages > 0 && root.browse.section === Browse.Music
        audio: root.audio
        metrics: root.metrics
    }

    // The filter leaves out all that there is.
    UiText {
        anchors.centerIn: parent
        width: parent.width - 2 * root.metrics.marginX
        visible: tabs.visible && root.onMenu && root.browse.shown === 0
        metrics: root.metrics
        color: Tokens.textSecondary
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: qsTr("Nothing matches this filter")
    }

    Section {
        page: Browse.Downloads
        content: Item {
            DownloadsView {
                anchors.fill: parent
                anchors.topMargin: (root.metrics.upright ? 150 : 130) * root.metrics.unit
                anchors.bottomMargin: root.footOver(menu.footHeight)
                clip: true
                audio: root.audio
                metrics: root.metrics
                inAlbum: false
                focused: root.browse.inMenu !== true
            }
        }
    }

    Section {
        page: Browse.Search
        content: SearchView {
            footHeight: root.footOver(menu.footHeight) - hintsRoom
            hintsRoom: root.hintsRoom
            audio: root.audio
            metrics: root.metrics
        }
    }

    Section {
        page: Browse.Settings
        always: true
        content: SettingsView {
            footHeight: root.footOver(menu.footHeight)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Waiting {
        anchors.centerIn: parent
        metrics: root.metrics
        expected: root.empty && !root.settled
    }

    NothingToPlay {
        anchors.centerIn: parent
        width: parent.width - 2 * root.metrics.marginX
        visible: root.empty && root.settled
        audio: root.audio
        metrics: root.metrics
    }

    HomeMenu {
        id: menu

        metrics: root.metrics
        audio: root.audio
        upright: root.metrics.upright
        scrolled: [home, books, podcasts].reduce((down, section) => Math.max(down, section.scrolled), 0)
    }

    component Section: MenuPage {
        // A Browse.Section.
        required property int page

        // Whether it is there without any music.
        property bool always: false

        showing: (always || root.browse.pages > 0) && root.browse.section === page ? "open" : ""
    }

    // One of the parts of the music, under the tabs.
    component Part: Section {
        // A Browse.Tab.
        required property int tab

        page: Browse.Music
        showing: root.browse.pages > 0 && root.browse.section === page && root.browse.tab === tab ? "open" : ""
    }

    Component {
        id: artist

        AlbumsPage {
            footRoom: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
            artist: root.browse.artist ?? -1
        }
    }

    Component {
        id: album

        AlbumPage {
            footHeight: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: genre

        GenrePage {
            footHeight: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: book

        BookPage {
            footHeight: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: podcast

        PodcastPage {
            footHeight: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: suggestions

        SuggestionsPage {
            footRoom: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: kept

        Item {
            readonly property alias scroller: songs
            property string name

            DownloadsView {
                id: songs

                anchors.fill: parent
                anchors.topMargin: 130 * root.metrics.unit
                anchors.bottomMargin: root.footOver(0)
                clip: true
                audio: root.audio
                metrics: root.metrics
                inAlbum: true
                focused: true
            }

            // Kept while the page leaves.
            Component.onCompleted: name = root.browse.kept
        }
    }

    Component {
        id: playlist

        PlaylistPage {
            footHeight: root.footOver(0)
            audio: root.audio
            metrics: root.metrics
        }
    }
}
