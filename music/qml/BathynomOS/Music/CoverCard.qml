import QtQuick
import BathynomOS.Kit

// An album, an artist or a playlist by a cover, and what is written under it.
CaptionedCard {
    id: root

    // The address of the only cover, without the width; empty for none.
    property string cover
    // All its songs were copied from the server.
    property bool downloaded: false
    // How much of a book was heard, from 0 to 1; undefined unless the listener is in it.
    property var heard

    covers: cover !== "" ? [cover] : []
    icon: "music-notes-fill"

    ProgressLine {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: root.metrics.space3
        height: root.metrics.space2
        radius: height / 2
        visible: root.heard !== undefined
        progress: root.heard ?? 0
    }

    Badge {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.margins: root.metrics.space3
        visible: root.downloaded
        metrics: root.metrics
        icon: "download-simple"
    }
}
