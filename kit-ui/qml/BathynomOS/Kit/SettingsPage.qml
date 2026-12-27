pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// The settings, one under the other, below their title.
Item {
    id: root

    required property WindowMetrics metrics
    // What the menu and the hints take at the bottom.
    required property real footHeight
    // Each has a `label`, and may have `details` under it, and at its end a `value`, or
    // whether it is `on`.
    required property var lines
    required property int place
    // The focus is not in the menu, nor under a dialog or a finger.
    required property bool focusShown

    property string title: qsTr("Settings")
    // Before the title.
    property alias lead: heading.data
    readonly property Flickable scroller: list

    signal chosen(int index)
    signal quitChosen

    Row {
        id: heading

        x: root.metrics.marginX
        y: 150 * root.metrics.unit
        height: 96 * root.metrics.unit
        spacing: root.metrics.space5
    }

    UiText {
        anchors.left: heading.right
        anchors.leftMargin: heading.width > 0 ? heading.spacing : 0
        anchors.right: quit.visible ? quit.left : quit.right
        anchors.rightMargin: quit.visible ? heading.spacing : 0
        anchors.verticalCenter: heading.verticalCenter
        elide: Text.ElideRight
        metrics: root.metrics
        textStyle: UiText.Title
        text: root.title
    }

    QuitButton {
        id: quit

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.marginX
        anchors.verticalCenter: heading.verticalCenter
        metrics: root.metrics
        onChosen: root.quitChosen()
    }

    FocusList {
        id: list

        x: root.metrics.lineX
        width: root.metrics.upright ? root.width - 2 * x : Math.min(1290 * root.metrics.unit, root.width - 2 * x)
        anchors.top: heading.bottom
        anchors.topMargin: root.metrics.space4
        anchors.bottom: parent.bottom
        anchors.bottomMargin: root.footHeight
        clip: true
        spacing: root.metrics.space3
        entries: root.lines.length
        place: root.place
        // Some of the line before and of the one after is in sight.
        preferredHighlightBegin: 96 * root.metrics.unit
        preferredHighlightEnd: height - preferredHighlightBegin

        delegate: Column {
            id: line

            required property int index

            readonly property var setting: root.lines[index] ?? ({})

            width: list.width
            spacing: root.metrics.space2

            SettingRow {
                id: row

                width: parent.width
                height: Math.max(implicitHeight, root.metrics.leastTouch)
                metrics: root.metrics
                label: line.setting.label ?? ""
                value: line.setting.value ?? ""
                focused: root.focusShown && line.index === root.place
                onTapped: root.chosen(line.index)

                Toggle {
                    anchors.right: parent.right
                    anchors.rightMargin: root.metrics.rowPadding
                    anchors.verticalCenter: parent.verticalCenter
                    visible: line.setting.on !== undefined
                    metrics: root.metrics
                    on: line.setting.on === true
                }
            }

            UiText {
                x: root.metrics.rowPadding
                width: parent.width - 2 * x
                visible: text !== ""
                bottomPadding: root.metrics.space4
                wrapMode: Text.Wrap
                metrics: root.metrics
                textStyle: UiText.Label
                color: Tokens.textSecondary
                text: line.setting.details ?? ""
            }
        }
    }
}
