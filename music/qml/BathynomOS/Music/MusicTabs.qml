import QtQuick
import BathynomOS.Kit
import BathynomOS.Music

// What the page of the music shows, side by side: they share a narrow window.
Row {
    id: root

    required property Music music
    required property WindowMetrics metrics

    readonly property var browse: music.browse
    readonly property var tabs: [
        {
            tab: Browse.Albums,
            name: qsTr("Albums"),
            shown: true
        },
        {
            tab: Browse.Artists,
            name: qsTr("Artists"),
            shown: browse.artists > 0
        },
        {
            tab: Browse.Songs,
            name: qsTr("Songs"),
            shown: true
        },
        {
            tab: Browse.Playlists,
            name: qsTr("Playlists"),
            shown: browse.playlists > 0
        }
    ].filter(tab => tab.shown)

    spacing: metrics.space1

    Repeater {
        model: root.tabs

        MenuEntry {
            required property var modelData

            metrics: root.metrics
            text: modelData.name
            current: root.browse.tab === modelData.tab
            focused: root.browse.onTabs && current
            width: root.metrics.upright ? (root.width - (root.tabs.length - 1) * root.spacing) / root.tabs.length : implicitWidth
            height: Math.max(implicitHeight, root.metrics.leastTouch)
            // The next one is there.
            reach: root.spacing / 2
            onChosen: root.music.touch(Touching.Tab, modelData.tab, 0)
        }
    }
}
