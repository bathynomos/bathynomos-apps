pragma ComponentBehavior: Bound

import QtQuick
import Hearth.Design
import Hearth.Kit
import Hearth.Music

// The settings, the search, and the pages of what there is to play.
Menu {
    id: root

    required property Music music

    // There is something to look for.
    readonly property bool searches: music.browse.pages > 0

    component SearchEntry: MenuEntry {
        metrics: root.metrics
        icon: "magnifying-glass"
        focused: root.music.browse.entry === Browse.Search
        current: root.music.browse.section === Browse.Search
        onChosen: root.music.touch(Touching.Page, Browse.Search, 0)
    }

    start: MenuEntry {
        width: height
        metrics: root.metrics
        disc: root.upright
        icon: "gear-six"
        focused: root.music.browse.entry === Browse.Settings
        current: root.music.browse.section === Browse.Settings
        reach: (root.upright ? 14 : 20) * root.metrics.unit
        onChosen: root.music.touch(Touching.Page, Browse.Settings, 0)
    }

    end: SearchEntry {
        visible: root.upright && root.searches
        disc: true
        reach: 14 * root.metrics.unit
    }

    SearchEntry {
        visible: !root.upright && root.searches
    }

    Repeater {
        model: [
            {
                page: Browse.Home,
                icon: "house",
                name: qsTr("Home"),
                shown: true
            },
            {
                page: Browse.Albums,
                icon: "disc",
                name: qsTr("Albums"),
                shown: root.music.browse.albums > 0
            },
            {
                page: Browse.Artists,
                icon: "user",
                name: qsTr("Artists"),
                shown: root.music.browse.artists > 0
            },
            {
                page: Browse.Playlists,
                icon: "list-bullets",
                name: qsTr("Playlists"),
                shown: root.music.browse.playlists > 0
            },
            {
                page: Browse.Downloads,
                icon: "download-simple",
                name: qsTr("Downloaded"),
                shown: root.music.browse.downloads === true
            }
        ]

        MenuEntry {
            required property var modelData

            metrics: root.metrics
            visible: modelData.shown
            focused: root.music.browse.entry === modelData.page
            current: root.music.browse.section === modelData.page
            text: modelData.name
            icon: modelData.icon
            stacked: root.upright
            width: root.upright ? root.entryWidth : implicitWidth
            onChosen: root.music.touch(Touching.Page, modelData.page, 0)
        }
    }
}
