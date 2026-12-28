import QtQuick
import BathynomOS.Kit
import BathynomOS.Cinema

// The films and the episodes that are on the console: all of them, or those of a
// series.
DownloadList {
    id: root

    required property Browser browser
    // The one whose episodes are listed; empty for all the downloads.
    required property string series

    entries: edition >= 0 ? browser.copyCount(series) : 0
    place: 0
    edition: browser.edition + browser.downloadsEdition
    // The posters stand, and the scenes of the episodes lie.
    pictureWidth: (series === "" ? (metrics.upright ? 176 : 180) : metrics.upright ? 256 : 320) * metrics.unit
    pictureShape: series === "" ? 3 / 2 : 9 / 16
    onAction: browser.copyOnAction
    taken: series === "" && browser.downloadsEdition >= 0 ? browser.copiedSize() : 0
    free: browser.downloadsEdition >= 0 ? browser.freeSpace() : 0
    describe: index => {
        const copy = browser.copyAt(series, index);
        if (series !== "" && copy.number !== undefined)
            //: The number of an episode, and its name.
            copy.name = qsTr("%1. %2").arg(copy.number).arg(copy.name);
        return copy;
    }
    details: copy => {
        if (copy.count !== undefined)
            //: The episodes of a series on the disk.
            return [qsTr("%n episode(s)", "", copy.count)];
        const words = [];
        if (copy.season !== undefined)
            //: The season and the episode of a series.
            words.push(qsTr("S%1 E%2").arg(copy.season).arg(copy.number));
        if (copy.minutes !== undefined)
            //: How long a film or an episode lasts, in minutes.
            words.push(qsTr("%1 min").arg(copy.minutes));
        return words;
    }
    onLineChosen: line => browser.touch(Browse.CopyLine, 0, line)
    onActionChosen: line => browser.touch(Browse.CopyAction, 0, line)

    // The list under an open series keeps the focus it had.
    Binding {
        target: root
        property: "place"
        value: root.browser.copyPlace
        when: root.browser.copiedSeries === root.series
        restoreMode: Binding.RestoreNone
    }
}
