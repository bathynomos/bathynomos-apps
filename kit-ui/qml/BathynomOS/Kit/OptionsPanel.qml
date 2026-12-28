pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// What can be done with what has the focus, in a panel from the left.
Item {
    id: root

    required property WindowMetrics metrics
    required property var buttonLabels
    required property bool confirmsRight
    // What they are of, undefined while they are closed: its `name`, what else there
    // is to say of it (`details`), its `cover`, which may be `round`, and the `lines`, of an `icon` and a
    // `label` each. One that `leads` opens another page.
    required property var about
    required property int focusIndex
    // How high a cover is for its width.
    property real coverShape: 1
    // In place of a cover that is not there. Without it, the names take its room.
    property Component noCover: null

    readonly property bool shown: about !== undefined
    // They are still seen as the panel leaves.
    property var held: ({})

    signal chosen(int index)
    signal closed

    function nudge(direction: int) {
        push.play(direction);
    }

    onAboutChanged: {
        if (about !== undefined)
            held = about;
    }
    enabled: shown
    opacity: shown ? 1 : 0
    visible: opacity > 0

    Behavior on opacity {
        id: fade

        NumberAnimation {
            duration: fade.targetValue > 0 ? Tokens.durationBase : Tokens.durationLeave
            easing.type: fade.targetValue > 0 ? Tokens.easingEnter : Tokens.easingExit
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim

        Tap {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.closed()
        }
    }

    Rectangle {
        x: root.shown || Motion.reduced ? 0 : -root.metrics.panelSlide
        width: root.metrics.overlayPanelWidth + SafeArea.left
        height: parent.height
        color: Tokens.bgOverlay

        // Nothing under it is touched.
        Tap {
            gesturePolicy: TapHandler.ReleaseWithinBounds
        }

        Behavior on x {
            enabled: !Motion.reduced

            SpringAnimation {
                spring: Tokens.panelSpring
                damping: Tokens.panelDamping
                epsilon: root.metrics.travelEpsilon
            }
        }

        // Behind the edge of the screen, for the spring to pass it.
        Rectangle {
            anchors.right: parent.left
            width: root.metrics.panelSlide
            height: parent.height
            color: parent.color
        }

        Row {
            id: heading

            x: SafeArea.left + root.metrics.panelPaddingX + root.metrics.rowPadding
            y: SafeArea.top + root.metrics.panelPaddingY
            width: parent.width - x - root.metrics.panelPaddingX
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
            x: SafeArea.left + root.metrics.panelPaddingX
            width: parent.width - x - root.metrics.panelPaddingX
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

        HintBar {
            x: SafeArea.left + root.metrics.panelPaddingX
            anchors.bottomMargin: root.metrics.marginBottom + SafeArea.bottom
            visible: !Touch.used
            metrics: root.metrics
            buttonLabels: root.buttonLabels
            confirmsRight: root.confirmsRight
            hints: [
                {
                    button: HintBar.Back,
                    label: qsTr("Back")
                },
                {
                    button: HintBar.Accept,
                    label: qsTr("Choose")
                }
            ]
        }
    }
}
