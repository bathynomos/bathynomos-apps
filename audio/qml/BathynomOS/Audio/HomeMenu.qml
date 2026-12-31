import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// The settings, the search, and the pages of what there is to play.
Menu {
    id: root

    required property Audio audio

    readonly property var browse: audio.browse

    settings: Browse.Settings
    search: Browse.Search
    searches: browse.pages > 0
    focusedPlace: browse.entry
    openPlace: browse.section
    onChosen: place => audio.touch(Touching.Page, place, 0)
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
            place: Browse.Podcasts,
            icon: "microphone",
            name: qsTr("Podcasts"),
            shown: true
        },
        {
            place: Browse.Music,
            icon: "music-notes",
            name: qsTr("Music"),
            shown: browse.albums > 0
        },
        {
            place: Browse.Downloads,
            icon: "download-simple",
            name: qsTr("Downloaded"),
            shown: browse.downloads === true
        }
    ].filter(page => page.shown)
}
