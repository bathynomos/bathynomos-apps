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

    // Others take the place of these.
    function reset(): void {
        positionViewAtBeginning();
        contentY -= topMargin;
        follow();
    }

    function fill(): void {
        if (entries < lines.count)
            lines.remove(entries, lines.count - entries);
        else if (entries > lines.count)
            lines.append(Array.from({
                length: entries - lines.count
            }, () => ({})));
        // It refuses a place that it does not have yet, and stays under a finger.
        if (!Touch.used)
            currentIndex = Qt.binding(() => root.place);
    }

    // It grows without going back to its start under a finger.
    model: ListModel {
        id: lines
    }
    onEntriesChanged: fill()
    Component.onCompleted: fill()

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
        height: Math.max(implicitHeight, root.metrics.leastTouch)
        // The next one is there.
        reach: root.spacing / 2
        metrics: root.metrics
        focused: root.focused && index === root.place
        current: index === root.place && !root.metrics.upright
        label: group.name || Words.unknown(root.view)
        value: Words.number(group.count ?? 0)
        onTapped: root.reader.choose(2, index)
    }
}
