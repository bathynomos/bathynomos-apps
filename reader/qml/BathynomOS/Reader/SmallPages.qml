pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// The pages of a book, small and side by side, to find one from afar.
FocusList {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool focused
    // The place that a finger looks for on the bar, or -1.
    required property int sought

    readonly property var view: reader.reading
    readonly property bool paired: view.display === "two"

    readonly property real pageWidth: height / 1.5
    readonly property real cardWidth: paired ? 2 * pageWidth : pageWidth

    onSoughtChanged: {
        halt();
        positionViewAtIndex(sought < 0 ? place : sought, ListView.Center);
    }

    // None is read before it is seen.
    entries: visible ? view.spreads ?? 0 : 0
    place: view.spread ?? 0
    orientation: ListView.Horizontal
    layoutDirection: view.goesLeft ? Qt.RightToLeft : Qt.LeftToRight
    spacing: metrics.space4
    leftMargin: metrics.marginX + SafeArea.left
    rightMargin: metrics.marginX + SafeArea.right
    cacheBuffer: 0
    preferredHighlightBegin: (width - cardWidth) / 2
    preferredHighlightEnd: (width + cardWidth) / 2

    delegate: Item {
        id: entry

        required property int index

        readonly property var pages: (root.view.edition, root.reader.spreadAt(index).pages ?? [])
        readonly property bool current: index === root.place

        // Many only go by on the way to a far page, and are not read.
        property bool stays: false

        width: root.cardWidth
        height: root.height

        Timer {
            interval: Tokens.durationBase
            running: true
            onTriggered: entry.stays = true
        }

        Row {
            id: row

            layoutDirection: root.layoutDirection
            opacity: entry.current ? 1 : 0.65
            anchors.horizontalCenter: parent.horizontalCenter

            Repeater {
                model: entry.pages

                delegate: CardPicture {
                    required property var modelData

                    // One that is as wide as two takes their place.
                    readonly property bool wide: root.paired && modelData.width > modelData.height

                    width: wide ? root.cardWidth : root.pageWidth
                    height: root.height
                    metrics: root.metrics
                    radius: root.metrics.radiusSmall
                    address: entry.stays ? modelData.small : ""
                    pictureWidth: Math.max(width, height * modelData.width / modelData.height)
                    verticalAlignment: Image.AlignTop
                }
            }
        }

        Item {
            anchors.fill: row

            FocusRing {
                visible: entry.current && root.focused
                metrics: root.metrics
                targetRadius: root.metrics.radiusSmall
                surface: Tokens.bgOverlay
            }
        }

        Tap {
            gesturePolicy: TapHandler.DragThreshold
            onTapped: root.reader.seekTo(entry.index)
        }
    }
}
