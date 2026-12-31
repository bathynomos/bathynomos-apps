pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// An audiobook and its chapters.
ItemPage {
    id: root

    required property Music music

    readonly property var browse: music.browse
    readonly property int bookAt: browse.book ?? -1
    readonly property var book: music.edition, music.bookAt(bookAt)
    readonly property bool started: book.heard !== undefined

    // By their `Browse.Spot`, with what a finger touches.
    readonly property var buttons: [
        {
            spot: Browse.Listen,
            touched: Touching.Listen,
            icon: Icons.path("play"),
            //: %1 is "Chapter 9".
            label: started ? qsTr("Resume %1").arg(Words.chapter(book.chapter)) : qsTr("Listen")
        },
        {
            spot: Browse.Restart,
            touched: Touching.Restart,
            icon: KitIcons.path("arrow-counter-clockwise"),
            label: qsTr("Restart")
        },
        {
            spot: Browse.Mark,
            touched: Touching.Mark,
            icon: Icons.path("check"),
            //: Under a button, about an audiobook: whether all of it was heard.
            label: book.finished === true ? qsTr("Listened") : qsTr("Mark listened")
        }
    ].filter(action => started || action.spot !== Browse.Restart)

    item: ({
            name: book.title ?? "",
            facts: Words.book(book),
            covers: book.cover ? [book.cover] : [],
            progress: book.heard ?? 0,
            left: started ? Words.left(book.left) : ""
        })
    icon: "book-open-fill"
    actions: buttons
    action: buttons.findIndex(button => button.spot === browse.spot)
    onActions: browse.spot !== Browse.Song
    entries: browse.chapters ?? 0
    place: browse.place ?? 0
    lineHeight: Math.max(metrics.rowHeight, metrics.touchTarget)
    onChosen: index => music.touch(buttons[index].touched, 0, 0)

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        ChapterRow {
            // Its words are where those of the page are.
            x: -root.metrics.rowPadding
            width: cell.GridView.view.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            chapter: (root.music.edition, root.music.chapterOf(root.bookAt, cell.index))
            current: chapter.current === true
            focused: root.browse.spot === Browse.Song && root.browse.song === cell.index && !Touch.used
            onChosen: root.music.touch(Touching.Song, cell.index, 0)
        }
    }
}
