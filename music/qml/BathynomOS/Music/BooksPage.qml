pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Music

// All the audiobooks.
CoverGrid {
    id: root

    entries: music.browse.books
    place: music.browse.focus ?? 0

    delegate: CoverCard {
        required property int index

        readonly property var book: root.music.edition, root.music.bookAt(index)

        width: root.cardWidth
        metrics: root.metrics
        icon: "book-open"
        cover: book.cover ?? ""
        title: book.title ?? ""
        subtitle: book.artist ?? ""
        heard: book.heard
        dimmed: book.finished === true
        focused: !root.music.browse.inMenu && index === root.place
        onChosen: root.music.touch(Touching.Cell, index, 0)
    }
}
