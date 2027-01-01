pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// The short home: what is under way, what is new, and a way to each medium.
FocusList {
    id: root

    required property WindowMetrics metrics
    required property var media

    readonly property var rows: [
        {
            heading: qsTr("Resume"),
            entries: TrialShelf.resumed,
            tall: metrics.upright ? 400 : 220
        },
        {
            heading: qsTr("New"),
            entries: TrialShelf.fresh,
            tall: metrics.upright ? 290 : 200
        }]

    signal chosen(int medium)

    entries: 3
    place: 0
    topMargin: 170 * metrics.unit
    bottomMargin: metrics.space6
    preferredHighlightBegin: topMargin
    preferredHighlightEnd: height - bottomMargin

    delegate: Loader {
        id: line

        required property int index

        width: root.width
        sourceComponent: index < 2 ? covers : doors

        Component {
            id: covers

            Column {
                readonly property var row: root.rows[line.index]
                readonly property real tall: row.tall * root.metrics.unit

                bottomPadding: root.metrics.space5

                RowHeading {
                    width: parent.width
                    metrics: root.metrics
                    text: parent.row.heading
                }

                // The covers keep their shape, and have one height.
                FocusList {
                    id: strip

                    readonly property var row: parent.row
                    readonly property real tall: parent.tall

                    width: parent.width
                    height: tall + root.metrics.space3 + 2 * root.metrics.captionLine
                    orientation: ListView.Horizontal
                    spacing: root.metrics.homeTileGap
                    leftMargin: root.metrics.marginX
                    rightMargin: root.metrics.marginX
                    entries: row.entries.length
                    place: 0

                    delegate: TrialCard {
                        required property int index

                        entry: strip.row.entries[index]
                        width: Math.round(strip.tall / entry.shape)
                        coverHeight: strip.tall
                        metrics: root.metrics
                    }
                }
            }
        }

        Component {
            id: doors

            Flow {
                leftPadding: root.metrics.marginX
                rightPadding: root.metrics.marginX
                topPadding: root.metrics.space4
                spacing: root.metrics.space4

                Repeater {
                    model: root.media

                    delegate: ActionPill {
                        required property int index
                        required property var modelData

                        metrics: root.metrics
                        icon: KitIcons.path(modelData.icon)
                        label: modelData.name
                        focused: false
                        current: true
                        onTapped: root.chosen(index)
                    }
                }
            }
        }
    }
}
