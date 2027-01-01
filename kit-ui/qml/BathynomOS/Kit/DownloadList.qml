pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// What was downloaded, a line for each: its picture, its name, what there is to
// know of it, and what can be done with its copy.
FocusList {
    id: root

    required property WindowMetrics metrics
    // Changes when what `describe` tells does.
    required property int edition
    // The line at a place: its `name`, the address of its `picture`, its `size` in bytes,
    // how many copies it opens on (`count`) or else its `state` and `progress`, as
    // `DownloadWords` has them.
    required property var describe
    // What is said of a line before that, one after the other.
    required property var details
    // The focus is in the list, on the action of its line or on the line itself.
    required property bool focused
    required property bool onAction

    required property real pictureWidth
    // How high the pictures are for their width.
    required property real pictureShape

    // What the copies take on the disk and what is left of it, in bytes, under a list
    // of all of them.
    property real taken: 0
    property real free: 0

    function about(copy: var): string {
        const last = copy.count === undefined ? DownloadWords.progress(copy) : copy.size > 0 ? DownloadWords.size(copy.size) : "";
        return [...details(copy), last].filter(Boolean).join(" · ");
    }

    signal lineChosen(int place)
    signal actionChosen(int place)

    delegate: Item {
        id: line

        required property int index
        readonly property var told: root.edition >= 0 ? root.describe(index) : ({})
        readonly property bool aimed: root.focused && root.place === index && !Touch.used

        width: ListView.view.width
        height: card.height + root.metrics.space5

        Tap {
            id: lineTap

            onTapped: root.lineChosen(line.index)
        }

        Card {
            id: card

            x: root.metrics.lineX
            anchors.verticalCenter: parent.verticalCenter
            width: root.pictureWidth
            height: width * root.pictureShape
            address: line.told.picture ?? ""
            focused: line.aimed && !root.onAction
            touched: lineTap.felt
            metrics: root.metrics
        }

        Column {
            anchors.left: card.right
            anchors.leftMargin: root.metrics.space4
            anchors.right: action.visible ? action.left : parent.right
            anchors.rightMargin: action.visible ? root.metrics.space4 : root.metrics.lineX
            anchors.verticalCenter: parent.verticalCenter
            spacing: 6 * root.metrics.unit

            UiText {
                width: parent.width
                text: line.told.name ?? ""
                elide: Text.ElideRight
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                metrics: root.metrics
                textStyle: UiText.Body
            }

            UiText {
                width: parent.width
                visible: text !== ""
                text: root.about(line.told)
                color: Tokens.textSecondary
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                elide: Text.ElideRight
                metrics: root.metrics
                textStyle: UiText.Caption
            }
        }

        Rectangle {
            id: action

            readonly property bool lit: line.aimed && root.onAction
            readonly property real progress: line.told.progress ?? -1

            anchors.right: parent.right
            anchors.rightMargin: root.metrics.lineX
            anchors.verticalCenter: parent.verticalCenter
            visible: line.told.state !== undefined
            width: 72 * root.metrics.unit
            height: width
            radius: width / 2
            color: lit ? Tokens.focusFill : Tokens.bgElevated
            transform: Lift {
                target: action
                focused: action.lit
            }

            PathShape {
                anchors.centerIn: parent
                path: DownloadWords.icon(line.told.state)
                drawingSize: Icons.viewBoxSize
                size: 34 * root.metrics.unit
                asynchronous: true
                color: action.lit ? Tokens.textOnFocus : Tokens.textPrimary
            }

            ProgressRing {
                anchors.fill: parent
                visible: action.progress >= 0
                metrics: root.metrics
                progress: Math.max(0, action.progress)
                lit: action.lit
            }

            Tap {
                id: actionTap

                margin: root.metrics.touchReach(action.height)
                gesturePolicy: TapHandler.WithinBounds
                onTapped: root.actionChosen(line.index)
            }

            Veil {
                shown: actionTap.felt
                radius: action.radius
            }
        }
    }

    footer: UiText {
        x: root.metrics.lineX
        visible: root.taken > 0
        //: What the downloads take on the disk, and what is left of it.
        text: qsTr("%1 downloaded · %2 free").arg(DownloadWords.size(root.taken)).arg(DownloadWords.size(root.free))
        color: Tokens.textSecondary
        metrics: root.metrics
        textStyle: UiText.Caption
    }
}
