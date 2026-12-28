import QtQuick
import BathynomOS.Kit
import BathynomOS.Reader

// The authors of a library, or its years, and how many series each has.
FocusList {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool focused
    // As Reader has the grids.
    required property var view

    entries: view.groups ?? 0
    place: view.group ?? 0
    spacing: metrics.space1
    clip: true
    topMargin: metrics.space4
    bottomMargin: metrics.space7 + metrics.space6
    preferredHighlightBegin: topMargin
    preferredHighlightEnd: height - bottomMargin

    delegate: ActionPill {
        required property int index

        readonly property var group: root.reader.edition, root.reader.groupAt(root.view.place, index)

        width: ListView.view.width
        metrics: root.metrics
        focused: root.focused && index === root.place
        current: index === root.place && !root.metrics.upright
        label: group.name || Words.unknown(root.view)
        value: Words.number(group.count ?? 0)
        onTapped: root.reader.choose(2, index)
    }
}
