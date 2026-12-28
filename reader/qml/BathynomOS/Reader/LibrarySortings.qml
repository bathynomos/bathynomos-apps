import QtQuick
import BathynomOS.Kit
import BathynomOS.Reader

// What a library can be sorted by, side by side.
Row {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool focused
    // As Reader has the grids.
    required property var view

    function name(sorting: string): string {
        switch (sorting) {
        case "authors":
            return qsTr("Authors");
        case "years":
            return qsTr("Years");
        default:
            //: All of them, in alphabetical order.
            return qsTr("Series");
        }
    }

    spacing: metrics.space1

    Repeater {
        model: root.view.sortings ?? []

        MenuEntry {
            required property int index
            required property string modelData

            metrics: root.metrics
            text: root.name(modelData)
            current: root.view.sorting === index
            focused: root.focused && current
            height: Math.max(implicitHeight, root.metrics.leastTouch)
            // The next one is there.
            reach: root.spacing / 2
            onChosen: root.reader.choose(1, index)
        }
    }
}
