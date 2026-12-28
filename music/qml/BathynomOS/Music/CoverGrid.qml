import QtQuick
import BathynomOS.Kit
import BathynomOS.Music

// A page of covers in lines.
PageGrid {
    id: root

    required property Music music
    // What the menu and the song that plays take at the bottom.
    required property real footRoom

    footHeight: metrics.upright ? 0 : footRoom
    overHeight: metrics.upright ? footRoom + SafeArea.bottom : 0
    // Two fit across a phone.
    leastWidth: metrics.upright ? 300 * metrics.unit : metrics.libraryTile
    coverShape: 1
    onArranged: columns => music.setColumns(columns)
}
