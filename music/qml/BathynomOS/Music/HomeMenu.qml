import QtQuick
import BathynomOS.Kit
import BathynomOS.Music

// The settings, the search, and the pages of what there is to play.
Menu {
    id: root

    required property Music music

    readonly property var browse: music.browse

    settings: Browse.Settings
    search: Browse.Search
    searches: browse.pages > 0
    focusedPlace: browse.entry
    openPlace: browse.section
    onChosen: place => music.touch(Touching.Page, place, 0)
    pages: [
        {
            place: Browse.Home,
            icon: "house",
            name: qsTr("Home"),
            shown: true
        },
        {
            place: Browse.Books,
            icon: "book-open",
            name: qsTr("Audiobooks"),
            shown: browse.books > 0
        },
        {
            place: Browse.Albums,
            icon: "disc",
            name: qsTr("Albums"),
            shown: browse.albums > 0
        },
        {
            place: Browse.Artists,
            icon: "user",
            name: qsTr("Artists"),
            shown: browse.artists > 0
        },
        {
            place: Browse.Playlists,
            icon: "list-bullets",
            name: qsTr("Playlists"),
            shown: browse.playlists > 0
        },
        {
            place: Browse.Downloads,
            icon: "download-simple",
            name: qsTr("Downloaded"),
            shown: browse.downloads === true
        }
    ].filter(page => page.shown)
}
