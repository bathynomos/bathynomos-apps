pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Cinema

// The search, with some genres or people below the letters.
SearchPage {
    id: root

    required property Browser browser

    // The menu has the focus.
    readonly property bool away: browser.menu >= 0 || Touch.used

    text: browser.edition > 0 ? browser.searchText() : ""
    typing: !away && browser.searchPart === Browse.Keys
    key: browser.key
    placeholder: qsTr("Film, series or actor")
    held: browser.depth > 0
    nothing: text !== "" && results.count === 0
    offered: qsTr("Recently added")
    onRetyped: text => browser.searchFor(text)
    onTapped: key => browser.touch(Browse.SearchKey, 0, key)
    onTextChanged: Qt.callLater(results.reset)

    below: [
        // Side by side in an upright window, where the room is for what is found.
        FocusList {
            id: ideas

            readonly property list<string> names: root.browser.edition > 0 ? root.browser.ideas() : []
            readonly property real lineHeight: Math.max(62 * root.metrics.unit, root.metrics.leastTouch)
            // Where the word of an idea starts in it.
            readonly property real wordX: 24 * root.metrics.unit

            // From one side of an upright window to the other, its words on the margins.
            x: root.metrics.upright ? -root.metrics.marginX : 0
            width: root.metrics.upright ? root.width : parent.width
            leftMargin: root.metrics.upright ? root.metrics.marginX - wordX : 0
            rightMargin: leftMargin
            height: root.metrics.upright ? lineHeight : count * lineHeight
            orientation: root.metrics.upright ? ListView.Horizontal : ListView.Vertical
            entries: names.length
            place: root.browser.idea
            preferredHighlightBegin: leftMargin
            preferredHighlightEnd: root.metrics.upright ? width - rightMargin : height

            delegate: Rectangle {
                id: idea

                required property int index

                readonly property bool focused: !root.away && root.browser.searchPart === Browse.Ideas && index === root.browser.idea

                width: Math.min(Math.ceil(name.implicitWidth), root.lettersWidth - 2 * name.x) + 2 * name.x
                height: ideas.lineHeight
                radius: height / 2
                color: focused ? Tokens.focusFill : "transparent"

                Tap {
                    id: tap

                    onTapped: root.browser.touch(Browse.SearchIdea, 0, idea.index)
                }

                Veil {
                    shown: tap.felt
                    radius: idea.radius
                }

                UiText {
                    id: name

                    x: ideas.wordX
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 2 * x
                    text: ideas.names[idea.index] ?? ""
                    color: idea.focused ? Tokens.textOnFocus : Tokens.textSecondary
                    elide: Text.ElideRight
                    metrics: root.metrics
                }
            }
        }
    ]

    PosterGrid {
        id: results

        headHeight: root.metrics.space5
        page: Browse.Search
        browser: root.browser
        metrics: root.metrics
        focused: !root.away && root.browser.searchPart === Browse.Found
        anchors.bottomMargin: 0
    }
}
