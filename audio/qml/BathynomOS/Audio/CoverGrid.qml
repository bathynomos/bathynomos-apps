import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

// A page of covers in lines.
PageGrid {
    id: root

    required property Audio audio
    // What the menu and the song that plays take at the bottom.
    required property real footRoom

    // The focus is on a card.
    readonly property bool lit: !audio.browse.inMenu && !audio.browse.onTabs && audio.browse.tool === Browse.NoTool
    // Another order starts from its first card.
    readonly property int looked: audio.browse.looked

    onLookedChanged: Qt.callLater(reset)

    footHeight: metrics.upright ? 0 : footRoom
    overHeight: metrics.upright ? footRoom + SafeArea.bottom : 0
    // Two fit across a phone.
    leastWidth: lineHeight > 0 ? width : metrics.upright ? 300 * metrics.unit : metrics.libraryTile
    coverShape: 1
    onArranged: columns => audio.setColumns(columns)
}
