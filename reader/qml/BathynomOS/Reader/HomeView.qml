pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// What there is to read.
Fading {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool covered
    // What the menu takes at the bottom.
    required property real footHeight

    readonly property var view: reader.home
    readonly property var featured: reader.featured
    readonly property alias scrolled: rows.scrolled

    function heading(row: var): string {
        switch (row.about) {
        case "started":
            //: Comics that the reader has not finished.
            return qsTr("Continue reading");
        case "drives":
            return Words.onDrives();
        case "copies":
            //: Comics of a server that can be read without it.
            return qsTr("Downloaded");
        case "new":
            //: The last comics of a library of the server. %1 is its name.
            return qsTr("Recently added: %1").arg(row.name);
        case "category":
            return row.name;
        default:
            return "";
        }
    }

    function rowAt(index: int): var {
        const row = (reader.homeEdition, view, reader.homeRowAt(index));
        return {
            heading: heading(row),
            count: row.count,
            column: row.column,
            alone: row.about === "notice"
        };
    }

    // What it is, in a few words.
    function facts(about: var): string {
        const book = Words.inSeries(about);
        //: How many books a series has.
        const books = !about.name && about.books ? qsTr("%n book(s)", "", about.books) : "";
        const genres = (about.genres ?? []).slice(0, 3).join(", ");
        const authors = (about.authors ?? []).slice(0, 2).join(", ");
        return [book || books, Words.place(about), genres, authors, about.year].filter(Boolean).join(" · ");
    }

    Connections {
        target: root.reader
        enabled: root.shown

        function onReturned() {
            rows.rise();
        }
    }

    // What it tells about changes with the focus, but not each time that the view
    // is described again.
    readonly property string featuredKey: featured.key ?? ""
    readonly property string rested: `${view.waiting} ${featuredKey}`

    onRestedChanged: resting.restart()

    Timer {
        id: resting

        interval: Tokens.durationSlow
        running: true
        onTriggered: root.reader.rest()
    }

    Waiting {
        anchors.centerIn: parent
        metrics: root.metrics
        expected: root.view.waiting && root.view.count === 0
    }

    RowsPage {
        id: rows

        anchors.fill: parent
        metrics: root.metrics
        focused: !root.covered && !Touch.used && root.view.row >= 0
        entries: root.view.count
        place: root.view.place
        rowAt: root.rowAt
        item: ({
                name: root.featured.series ?? root.featured.title,
                facts: root.facts(root.featured),
                summary: root.featured.summary,
                covers: root.featured.cover ? [root.featured.cover] : []
            })
        itemKey: root.featuredKey
        icon: KitIcons.path("book-open")
        coverIcon: "books"
        label: root.featured.series !== undefined ? Words.toRead(root.featured) : qsTr("Open")
        captioned: true
        footHeight: root.footHeight
        overHeight: (Touch.used ? 48 : 110) * root.metrics.unit
        onChosen: root.reader.choose(root.view.place, root.rowAt(root.view.place).column ?? 0)

        card: CoverCard {
            required property int index

            readonly property int line: ListView.view?.line ?? 0
            readonly property bool started: (root.reader.homeEdition, root.reader.homeRowAt(line)).about === "started"

            width: ListView.view?.cardWidth ?? 0
            metrics: root.metrics
            card: root.reader.homeEdition, root.reader.homeCardAt(line, index)
            focused: ListView.view?.lit === true && index === ListView.view.place
            title: {
                if (card.more)
                    //: The last card of a row, which opens all the others.
                    return qsTr("See all");
                return (started ? card.series : card.title) ?? "";
            }
            subtitle: started ? Words.inSeries(card) : (card.signature ?? "")
            onChosen: root.reader.choose(line, index)
        }

        other: NoticeRow {
            readonly property int line: parent?.line ?? 0
            readonly property var row: root.reader.homeEdition, root.reader.homeRowAt(line)

            width: rows.width
            metrics: root.metrics
            notice: row.notice ?? ""
            server: row.server ?? ""
            focused: parent?.lit === true
            onChosen: root.reader.choose(line, 0)
        }
    }
}
