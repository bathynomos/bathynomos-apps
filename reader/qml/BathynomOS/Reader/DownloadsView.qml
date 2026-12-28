import QtQuick
import BathynomOS.Kit
import BathynomOS.Reader

// What was downloaded: the series, or the books of the one that is open.
DownloadList {
    id: root

    required property Reader reader
    // It lists the books of a series.
    required property bool inSeries

    readonly property var view: reader.downloads

    entries: edition >= 0 ? reader.downloadCount(inSeries) : 0
    place: 0
    edition: reader.edition
    pictureWidth: (metrics.upright ? 160 : 140) * metrics.unit
    pictureShape: 3 / 2
    onAction: view.onAction
    taken: inSeries ? 0 : view.taken
    free: view.free
    describe: index => {
        const line = reader.downloadAt(inSeries, index);
        line.name = line.book ? Words.book(line.book.name) : line.title;
        return line;
    }
    details: line => line.count !== undefined ? [qsTr("%n book(s)", "", line.count)] : []
    onLineChosen: line => reader.choose(0, line)
    onActionChosen: line => reader.choose(1, line)

    // The list under an open series keeps the focus it had.
    Binding {
        target: root
        property: "place"
        value: root.view.place
        when: (root.view.series !== undefined) === root.inSeries
        restoreMode: Binding.RestoreNone
    }
}
