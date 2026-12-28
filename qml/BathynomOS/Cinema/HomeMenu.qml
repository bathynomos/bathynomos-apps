import QtQuick
import BathynomOS.Kit
import BathynomOS.Cinema

// The settings, behind the picture of the viewer, the search and the pages.
Menu {
    id: root

    required property Browser browser

    settings: Browse.Settings
    search: Browse.Search
    focusedPlace: browser.menu
    openPlace: browser.page
    onChosen: place => browser.touch(Browse.MenuEntry, 0, place)
    face: Avatar {
        address: root.browser.edition > 0 ? root.browser.viewer().picture ?? "" : ""
    }
    pages: [
        {
            place: Browse.Home,
            icon: "house",
            name: qsTr("Home"),
            shown: true
        },
        {
            place: Browse.Films,
            icon: "film-strip",
            name: qsTr("Films"),
            shown: true
        },
        {
            place: Browse.Series,
            icon: "monitor-play",
            name: qsTr("Series"),
            shown: true
        },
        {
            place: Browse.Tv,
            icon: "television",
            //: The channels of the television.
            name: qsTr("TV"),
            shown: browser.hasTv
        },
        {
            place: Browse.MyList,
            icon: "bookmark-simple",
            name: qsTr("My list"),
            shown: true
        },
        {
            place: Browse.Downloads,
            icon: "download-simple",
            name: qsTr("Downloaded"),
            shown: browser.hasDownloads
        }
    ].filter(page => page.shown)
}
