pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// What the page of the music shows, side by side, and what can be done with it: under
// the tabs of an upright window, and at the end of their line in another one.
Item {
    id: root

    required property Audio audio
    required property WindowMetrics metrics

    readonly property var browse: audio.browse
    readonly property var look: browse.look ?? {}
    readonly property var entries: [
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
            tab: Browse.Genres,
            name: qsTr("Genres"),
            shown: browse.genres > 0
        },
        {
            tab: Browse.Playlists,
            name: qsTr("Playlists"),
            shown: browse.playlists > 0
        }
    ].filter(entry => entry.shown)

    readonly property bool narrows: browse.tools > 1

    // Where the cards of this page start.
    function endOf(tab: int): real {
        const line = metrics.upright && tab !== Browse.Playlists ? tools.y + tools.height : tabs.height;
        return y + line + metrics.space2;
    }

    height: tools.y + tools.height

    FocusList {
        id: tabs

        width: root.metrics.upright ? root.width : tools.x
        height: Math.max(60 * root.metrics.unit, root.metrics.leastTouch)
        orientation: ListView.Horizontal
        leftMargin: root.metrics.marginX
        rightMargin: root.metrics.marginX
        preferredHighlightBegin: leftMargin
        preferredHighlightEnd: width - rightMargin
        spacing: root.metrics.space1
        clip: !root.metrics.upright
        entries: root.entries.length
        place: root.entries.findIndex(entry => entry.tab === root.browse.tab)

        delegate: MenuEntry {
            required property int index

            readonly property var entry: root.entries[index] ?? {}

            metrics: root.metrics
            text: entry.name ?? ""
            current: root.browse.tab === entry.tab
            focused: root.browse.onTabs && current
            height: ListView.view.height
            // The next one is there.
            reach: tabs.spacing / 2
            onChosen: root.audio.touch(Touching.Tab, entry.tab, 0)
        }
    }

    Row {
        id: tools

        x: root.metrics.upright ? root.metrics.marginX : root.width - root.metrics.marginX - width
        y: root.metrics.upright ? tabs.height + root.metrics.space3 : (tabs.height - height) / 2
        spacing: root.metrics.space2
        visible: root.browse.tools > 0

        ToolPill {
            metrics: root.metrics
            icon: "sort-ascending"
            text: Words.sorting(root.look.sorting)
            opens: true
            focused: root.browse.tool === Browse.Sort
            onChosen: root.audio.touch(Touching.Tool, Browse.Sort, 0)
        }

        ToolPill {
            readonly property string filter: Words.filter(root.look)

            visible: root.narrows
            metrics: root.metrics
            icon: "funnel-simple"
            //: The button that opens what a page can leave out.
            text: filter || qsTr("Filter")
            on: filter !== ""
            focused: root.browse.tool === Browse.Filter
            onChosen: root.audio.touch(Touching.Tool, Browse.Filter, 0)
        }

        ToolPill {
            visible: root.narrows
            metrics: root.metrics
            icon: "shuffle"
            text: root.metrics.upright ? "" : qsTr("Shuffle")
            focused: root.browse.tool === Browse.Mix
            onChosen: root.audio.touch(Touching.Tool, Browse.Mix, 0)
        }
    }
}
