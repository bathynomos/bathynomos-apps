pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// A page of rows of cards: what tells of the one that has the focus, over the rows,
// which push it out of the way in an upright window.
Item {
    id: root

    required property WindowMetrics metrics
    // Otherwise the menu, or what covers the page, has the focus.
    required property bool focused
    // How many rows there are, and the one that has the focus, or gets it back.
    required property int entries
    required property int place
    // Tells of the row at an index: its `heading`, the `count` of its cards, the
    // `column` that has the focus, or gets it back, and whether its cards are `wide`.
    // One without cards is `alone`.
    required property var rowAt
    // A card, whose view has the index of its `line`, whether it is `wide`, and whether
    // the focus is on the card at its `place`, as `lit`. Its own place in the row comes
    // `first` after its index.
    required property Component card
    // What a row without cards shows; it is told its `line`, and whether it is `lit`.
    property Component other: null

    // What the page tells of, as that of ItemPage.
    required property var item
    // Names it.
    property string itemKey
    // That is the first card of the first row, which then starts with the second.
    property bool leads: false
    // The colours of its cover are behind it.
    property bool tinted: false
    // What its button does there, for a finger.
    property string label
    property string icon
    // Of KitIcons, in place of a cover.
    property string coverIcon

    property real cardWidth: metrics.rowCardWidth((metrics.upright ? 250 : 200) * metrics.unit)
    // How high a cover is for its width.
    property real coverShape: 1.42
    // How high the cover over the rows is at most.
    property real coverHeight: 568 * metrics.unit
    // There are words under the cards.
    property bool captioned: false
    // What the menu takes at the bottom.
    property real footHeight: 0
    // What stands over the rows at the bottom of an upright window.
    property real overHeight: 0
    property bool seen: true

    readonly property Flickable scroller: lines
    readonly property bool ready: !behind.active || (behind.item as Backdrop)?.ready === true
    readonly property real scrolled: metrics.upright ? lines.contentY - lines.originY : 0

    readonly property bool hasCover: item.covers !== undefined
    readonly property bool hasPicture: !hasCover
    // At most, with some room left between the cover and the menu.
    readonly property real headHeight: Math.min((hasCover ? 0.54 : 0.5) * (height - footHeight), hasCover ? coverHeight + 332 * metrics.unit : 900 * metrics.unit)
    // The menu, over the cover, and the button under it.
    readonly property real aroundCover: 142 * metrics.unit + 2 * metrics.space5 + metrics.buttonHeight
    readonly property real wideWidth: metrics.rowCardWidth(392 * metrics.unit)
    readonly property real cardHeight: Math.round(coverShape * cardWidth) + (captioned ? metrics.space3 + 2 * metrics.captionLine : 0)
    // Of a window that lies down: one row, and the heading of the next, at the bottom.
    readonly property real rowHeight: cardHeight + (captioned ? 100 : 126) * metrics.unit
    // Captions would mix with the hints: rows end over them.
    readonly property real hintsHeight: captioned && !metrics.upright ? 124 * metrics.unit : 0
    readonly property real rowsHeight: rowHeight + 52 * metrics.unit + hintsHeight

    // The button of the page was touched.
    signal chosen
    // A finger touched what it tells of, or stayed on it.
    signal opened
    signal held

    // A finger goes back to the first row.
    function rise() {
        lines.rise();
    }

    Passage {
        x: root.metrics.marginX
        y: 124 * root.metrics.unit
        width: root.width - 2 * x
        height: root.height - root.rowsHeight - y - 20 * root.metrics.unit
        visible: !root.metrics.upright
        showing: root.itemKey

        Scene {
            ready: info.ready

            ItemInfo {
                id: info

                anchors.bottom: parent.bottom
                width: Math.min(900 * root.metrics.unit, parent.width)
                item: root.item
                metrics: root.metrics
            }
        }
    }

    // An upright page moves with its picture.
    Bleed {
        Loader {
            id: behind

            anchors.fill: parent
            active: root.metrics.upright && (root.hasPicture || root.tinted)
            sourceComponent: Backdrop {
                address: (root.tinted ? root.item.covers?.[0] : root.item.backdrop) ?? ""
                soft: root.tinted
                metrics: root.metrics
                page: lines
                seen: root.seen
            }
        }
    }

    FocusList {
        id: lines

        anchors.fill: parent
        anchors.topMargin: root.metrics.upright ? 0 : root.height - root.rowsHeight
        anchors.bottomMargin: root.footHeight + root.hintsHeight
        bottomMargin: root.metrics.upright ? root.overHeight : 0
        clip: !root.metrics.upright
        entries: root.entries
        place: root.place
        // What the menu has at the top of an upright window.
        edge: root.metrics.upright ? 150 * root.metrics.unit : 0
        preferredHighlightBegin: root.metrics.upright && place === 0 ? root.headHeight : edge
        preferredHighlightEnd: root.metrics.upright ? height - bottomMargin : root.rowHeight
        header: root.metrics.upright ? head : null
        // The last row comes to the top too.
        footer: Item {
            width: 1
            height: root.metrics.upright ? root.metrics.space5 : lines.height - root.rowHeight
        }

        delegate: Loader {
            id: line

            required property int index

            readonly property var row: root.rowAt(index)
            readonly property bool current: index === root.place
            readonly property int first: root.leads && index === 0 ? 1 : 0
            readonly property int count: (row.count ?? 0) - first
            readonly property bool isEmpty: row.alone !== true && count <= 0

            width: lines.width
            // Rows of one height only when the first one on the screen has the focus.
            height: root.metrics.upright ? (isEmpty ? 0 : implicitHeight) : Math.max(implicitHeight, root.rowHeight)
            opacity: current || Touch.used ? 1 : 0.45
            sourceComponent: isEmpty ? null : row.alone === true ? alone : cards

            Behavior on opacity {
                NumberAnimation {
                    duration: Tokens.durationBase
                }
            }

            Component {
                id: alone

                Loader {
                    readonly property int line: line.index
                    readonly property bool lit: root.focused && line.current

                    sourceComponent: root.other
                }
            }

            Component {
                id: cards

                Column {
                    readonly property bool wide: line.row.wide === true

                    bottomPadding: {
                        if (!root.metrics.upright)
                            return 0;
                        return (root.captioned ? 40 : wide ? 122 : 80) * root.metrics.unit;
                    }

                    RowHeading {
                        width: parent.width
                        text: line.row.heading ?? ""
                        metrics: root.metrics
                    }

                    CardRow {
                        readonly property int line: line.index
                        readonly property bool lit: root.focused && line.current
                        readonly property bool wide: parent.wide

                        width: parent.width
                        height: parent.wide ? 220 / 392 * cardWidth : root.cardHeight
                        cardWidth: parent.wide ? root.wideWidth : root.cardWidth
                        metrics: root.metrics
                        entries: line.count
                        first: line.first
                        place: Math.max(0, (line.row.column ?? 0) - first)
                        delegate: root.card
                    }
                }
            }
        }
    }

    Component {
        id: head

        Item {
            width: lines.width
            height: root.headHeight

            Column {
                x: root.metrics.marginX
                anchors.bottom: parent.bottom
                anchors.bottomMargin: root.metrics.space5
                width: parent.width - 2 * x
                spacing: root.hasCover ? root.metrics.space5 : root.metrics.space4
                visible: root.itemKey !== ""

                Row {
                    width: parent.width
                    spacing: root.metrics.space5

                    Tap {
                        id: tap

                        enabled: root.leads
                        onTapped: root.opened()
                        onLongPressed: root.held()
                    }

                    CoverPicture {
                        id: cover

                        visible: root.hasCover
                        // Between the menu and the button.
                        height: Math.min(root.coverHeight, root.headHeight - root.aroundCover)
                        width: height / root.coverShape
                        metrics: root.metrics
                        covers: root.item.covers ?? []
                        icon: root.coverIcon
                        touched: tap.felt
                    }

                    ItemInfo {
                        anchors.bottom: parent.bottom
                        width: parent.width - (cover.visible ? cover.width + parent.spacing : 0)
                        item: root.item
                        metrics: root.metrics
                        brief: !root.hasCover
                        narrow: root.hasCover
                    }
                }

                ActionPill {
                    // What has the focus says it to a controller.
                    visible: Touch.used
                    width: Math.min(900 * root.metrics.unit, parent.width)
                    centered: true
                    icon: root.icon
                    label: root.label
                    focused: false
                    primary: true
                    metrics: root.metrics
                    onTapped: root.chosen()
                }
            }
        }
    }
}
