import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// What was downloaded: the albums, or the songs of the one that is open.
DownloadList {
    id: root

    required property Audio audio
    // It lists the songs of an album.
    required property bool inAlbum

    entries: edition >= 0 ? audio.keptCount(inAlbum) : 0
    place: 0
    edition: audio.keptEdition + audio.edition
    pictureWidth: (inAlbum ? 120 : 180) * metrics.unit
    pictureShape: 1
    onAction: audio.keptOnAction
    taken: !inAlbum && edition >= 0 ? audio.keptSize() : 0
    free: !inAlbum && edition >= 0 ? audio.freeSpace() : 0
    describe: index => {
        const line = audio.keptAt(inAlbum, index);
        if (line.number !== undefined)
            //: The number of a song in its album, and its title.
            line.name = qsTr("%1. %2").arg(line.number).arg(line.name);
        return line;
    }
    details: line => [line.artist, Words.songs(line.count ?? 0), Words.episodes(line.episodes ?? 0)]
    onLineChosen: line => audio.touch(Touching.Kept, line, 0)
    onActionChosen: line => audio.touch(Touching.KeptAction, line, 0)

    // The list under an open album keeps the focus it had.
    Binding {
        target: root
        property: "place"
        value: root.audio.keptPlace
        when: (root.audio.browse.leaf === Browse.Kept) === root.inAlbum
        restoreMode: Binding.RestoreNone
    }
}
