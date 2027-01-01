pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What a page of the music can be sorted by, or leave out.
SidePanel {
    id: root

    required property Audio audio

    readonly property var panel: audio.panel
    // It is still seen as the panel leaves.
    property string sheet

    function title(): string {
        switch (sheet) {
        case "sorting":
            //: Over what the albums can be sorted by.
            return qsTr("Sort by");
        case "filter":
            return qsTr("Filter");
        default:
            return facet(sheet);
        }
    }

    function facet(name: string): string {
        switch (name) {
        case "genre":
            return qsTr("Genre");
        case "decade":
            return qsTr("Decade");
        default:
            return qsTr("Artist");
        }
    }

    function label(line: var): string {
        switch (line.kind) {
        case "sorting":
            return Words.sorting(line.name);
        case "reversed":
            return qsTr("Reverse order");
        case "facet":
            return facet(line.name);
        case "any":
            //: Any genre, decade or artist.
            return qsTr("All");
        case "value":
            return sheet === "decade" ? Words.decade(line.value) : line.value ?? "";
        case "switch":
            return Words.narrowing(line.name);
        case "clear":
            //: Takes back all that the filter leaves out.
            return qsTr("Clear all");
        default:
            return "";
        }
    }

    function value(line: var): string {
        if (line.kind !== "facet")
            return "";
        if (line.value === undefined)
            return qsTr("All");
        return line.name === "decade" ? Words.decade(line.value) : line.value;
    }

    onPanelChanged: {
        if (panel.sheet !== undefined)
            sheet = panel.sheet;
    }
    buttonLabels: audio.buttonLabels
    confirmsRight: audio.confirmsRight
    shown: panel.sheet !== undefined
    onClosed: audio.goBack()

    UiText {
        id: heading

        x: root.metrics.rowPadding
        width: parent.width - 2 * x
        metrics: root.metrics
        textStyle: UiText.Title
        elide: Text.ElideRight
        text: root.title()
    }

    FocusList {
        id: lines

        anchors.fill: parent
        anchors.topMargin: heading.height + root.metrics.space4
        entries: root.panel.count ?? 0
        place: root.panel.focus ?? 0
        clip: true
        bottomMargin: (Touch.used ? root.metrics.space5 : root.metrics.space7 + root.metrics.space5) + SafeArea.bottom
        preferredHighlightBegin: 0
        preferredHighlightEnd: height - bottomMargin
        transform: Nudge {
            id: push

            metrics: root.metrics
        }

        delegate: RowFrame {
            id: row

            required property int index

            readonly property var line: root.panel, root.audio.panelAt(index)
            readonly property bool switches: line.kind === "switch" || line.kind === "reversed"

            width: ListView.view.width
            height: Math.max(implicitHeight, root.metrics.touchTarget)
            metrics: root.metrics
            focused: root.shown && index === lines.place && !Touch.used

            Tap {
                id: tap

                onTapped: root.audio.touch(Touching.Choice, row.index, 0)
            }

            Veil {
                shown: tap.felt
                radius: row.radius
            }

            UiText {
                id: name

                anchors.verticalCenter: parent.verticalCenter
                x: root.metrics.rowPadding
                width: Math.min(implicitWidth, ends.x - x - root.metrics.space3)
                metrics: root.metrics
                elide: Text.ElideRight
                text: root.label(row.line)
            }

            Row {
                id: ends

                anchors.right: parent.right
                anchors.rightMargin: root.metrics.rowPadding
                anchors.verticalCenter: parent.verticalCenter
                spacing: root.metrics.space2

                UiText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, row.width / 2)
                    visible: text !== ""
                    metrics: root.metrics
                    textStyle: UiText.Label
                    color: Tokens.textSecondary
                    elide: Text.ElideRight
                    text: root.value(row.line)
                }

                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: row.line.kind === "facet" || !row.switches && row.line.chosen === true
                    name: row.line.kind === "facet" ? "caret-right" : "check"
                    size: row.line.kind === "facet" ? root.metrics.chevronSize : root.metrics.iconRow
                    color: row.line.kind === "facet" ? Tokens.textSecondary : Tokens.textPrimary
                }

                Toggle {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: row.switches
                    metrics: root.metrics
                    on: row.line.chosen === true
                }
            }
        }
    }

    Connections {
        target: root.audio
        enabled: root.shown

        function onNudged(direction) {
            push.play(direction);
        }
    }
}
