pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// What can be done with what has the focus, in a panel from the left.
SidePanel {
    id: root

    // What they are of, undefined while they are closed: its `name`, what else there
    // is to say of it (`details`), its `cover`, which may be `round`, and the `lines`, of an `icon` and a
    // `label` each. One that `leads` opens another page.
    required property var about
    required property int focusIndex
    // How high a cover is for its width.
    property real coverShape: 1
    // In place of a cover that is not there. Without it, the names take its room.
    property Component noCover: null

    // They are still seen as the panel leaves.
    property var held: ({})

    signal chosen(int index)

    function nudge(direction: int) {
        push.play(direction);
    }

    onAboutChanged: {
        if (about !== undefined)
            held = about;
    }
    shown: about !== undefined

    Row {
        id: heading

        x: root.metrics.rowPadding
        width: parent.width - x
        spacing: root.metrics.space4

        CardPicture {
            id: cover

            readonly property bool missing: address === "" || status === Image.Error

            width: 120 * root.metrics.unit
            height: Math.round(root.coverShape * width)
            visible: !missing || root.noCover !== null
            radius: root.held.round === true ? width / 2 : root.metrics.radiusSmall
            metrics: root.metrics
            address: root.held.cover ?? ""

            Loader {
                anchors.fill: parent
                active: cover.missing
                sourceComponent: root.noCover
            }
        }

        Column {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - (cover.visible ? cover.width + heading.spacing : 0)

            UiText {
                width: parent.width
                metrics: root.metrics
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                text: root.held.name ?? ""
            }

            UiText {
                width: parent.width
                visible: text !== ""
                metrics: root.metrics
                textStyle: UiText.Caption
                color: Tokens.textSecondary
                elide: Text.ElideRight
                text: root.held.details ?? ""
            }
        }
    }

    Column {
        anchors.top: heading.bottom
        anchors.topMargin: root.metrics.space5
        width: parent.width
        transform: Nudge {
            id: push

            metrics: root.metrics
        }

        Repeater {
            model: root.held.lines?.length ?? 0

            delegate: RowFrame {
                id: row

                required property int index

                readonly property var line: root.held.lines[index] ?? {}
                readonly property bool leads: line.leads === true

                width: parent.width
                height: Math.max(implicitHeight, root.metrics.touchTarget)
                metrics: root.metrics
                leadingWidth: root.metrics.iconRow
                focused: root.shown && index === root.focusIndex && !Touch.used

                Tap {
                    id: tap

                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: root.chosen(row.index)
                }

                Veil {
                    shown: tap.felt
                    radius: row.radius
                }

                PathShape {
                    x: root.metrics.rowPadding
                    anchors.verticalCenter: parent.verticalCenter
                    path: row.line.icon ?? ""
                    drawingSize: Icons.viewBoxSize
                    size: root.metrics.iconRow
                    color: Tokens.textPrimary
                }

                UiText {
                    anchors.left: parent.left
                    anchors.leftMargin: row.contentX
                    anchors.right: row.leads ? caret.left : parent.right
                    anchors.rightMargin: row.leads ? 0 : root.metrics.rowPadding
                    anchors.verticalCenter: parent.verticalCenter
                    metrics: root.metrics
                    elide: Text.ElideRight
                    text: row.line.label ?? ""
                }

                Icon {
                    id: caret

                    anchors.right: parent.right
                    anchors.rightMargin: root.metrics.rowPadding - root.metrics.chevronOffset
                    anchors.verticalCenter: parent.verticalCenter
                    visible: row.leads
                    name: "caret-right"
                    size: root.metrics.chevronSize
                    color: Tokens.textSecondary
                }
            }
        }
    }
}
