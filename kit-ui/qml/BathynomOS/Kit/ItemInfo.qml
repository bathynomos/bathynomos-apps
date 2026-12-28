import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// What a title is: its logo or its name, and what it is about.
Column {
    id: root

    // As that of ItemPage.
    required property var item
    required property Metrics metrics
    // Without what it is about.
    property bool brief: false
    // Beside a cover, where a long name has little room.
    property bool narrow: false

    readonly property alias ready: name.ready

    spacing: root.metrics.space3

    ItemName {
        id: name

        width: root.width
        item: root.item
        logoWidth: Math.min(600 * root.metrics.unit, root.width)
        logoHeight: 150 * root.metrics.unit
        metrics: root.metrics
        narrow: root.narrow
    }

    UiText {
        width: root.width
        visible: text !== ""
        metrics: root.metrics
        text: root.item.facts ?? ""
        wrapMode: Text.Wrap
        maximumLineCount: 2
        elide: Text.ElideRight
        color: Tokens.textSecondary
        textStyle: UiText.Caption
    }

    ItemAbout {
        width: root.width
        visible: !root.brief
        item: root.item
        metrics: root.metrics
    }
}
