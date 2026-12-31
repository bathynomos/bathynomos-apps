pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Kit
import BathynomOS.Music

// What there is to play: the pages of the menu, and those that are open over them.
Navigation {
    id: root

    required property Music music
    // What the song that plays takes over the bottom of each page, in an upright
    // window.
    required property real barHeight

    readonly property var browse: music.browse
    readonly property bool onMenu: browse.leaf === Browse.Nothing
    // What the menu takes at the bottom of the page that is seen.
    readonly property real menuHeight: onMenu ? menu.footHeight : 0
    // There is nothing on the home.
    readonly property bool empty: browse.pages === 0 && browse.section === Browse.Home
    // All that can bring some music has answered.
    readonly property bool settled: music.ready && !music.awaitingServer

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
        case Browse.Kept:
            return "kept";
        case Browse.Book:
            return "book";
        default:
            return "playlist";
        }
    }

    above: onMenu ? "" : `${kind()} ${browse.depth}`
    kinds: ({
            artist: artist,
            album: album,
            playlist: playlist,
            kept: kept,
            book: book
        })
    onBackChosen: music.goBack()

    Section {
        id: home

        page: Browse.Home
        content: HomePage {
            overHeight: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        id: books

        page: Browse.Books
        content: BooksPage {
            footRoom: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        id: albums

        page: Browse.Albums
        content: AlbumsPage {
            footRoom: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        id: artists

        page: Browse.Artists
        content: ArtistsPage {
            footRoom: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        id: playlists

        page: Browse.Playlists
        content: PlaylistsPage {
            footRoom: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        page: Browse.Downloads
        content: Item {
            DownloadsView {
                anchors.fill: parent
                anchors.topMargin: (root.metrics.upright ? 150 : 130) * root.metrics.unit
                anchors.bottomMargin: root.footOver(menu.footHeight)
                clip: true
                music: root.music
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
            music: root.music
            metrics: root.metrics
        }
    }

    Section {
        page: Browse.Settings
        always: true
        content: SettingsView {
            footHeight: root.footOver(menu.footHeight)
            music: root.music
            metrics: root.metrics
        }
    }

    Waiting {
        anchors.centerIn: parent
        metrics: root.metrics
        expected: root.empty && !root.settled
    }

    NoMusic {
        anchors.centerIn: parent
        width: parent.width - 2 * root.metrics.marginX
        visible: root.empty && root.settled
        music: root.music
        metrics: root.metrics
    }

    HomeMenu {
        id: menu

        metrics: root.metrics
        music: root.music
        upright: root.metrics.upright
        scrolled: [home, books, albums, artists, playlists].reduce((down, section) => Math.max(down, section.scrolled), 0)
    }

    component Section: MenuPage {
        // A Browse.Section.
        required property int page

        // Whether it is there without any music.
        property bool always: false

        showing: (always || root.browse.pages > 0) && root.browse.section === page ? "open" : ""
    }

    Component {
        id: artist

        AlbumsPage {
            footRoom: root.footOver(0)
            music: root.music
            metrics: root.metrics
            artist: root.browse.artist ?? -1
        }
    }

    Component {
        id: album

        AlbumPage {
            footHeight: root.footOver(0)
            music: root.music
            metrics: root.metrics
        }
    }

    Component {
        id: book

        BookPage {
            footHeight: root.footOver(0)
            music: root.music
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
                music: root.music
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
            music: root.music
            metrics: root.metrics
        }
    }
}
