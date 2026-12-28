pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// The pages of the menu, and those that are open over them.
Navigation {
    id: root

    required property Reader reader
    // A dialog has the focus.
    required property bool covered

    readonly property bool inMenu: reader.menu.focus >= 0
    // What the menu takes at the bottom.
    readonly property real footHeight: menu.footHeight

    function back(): string {
        const library = reader.library;
        const overGroups = reader.root === Reading.Library && metrics.upright && library.groups > 0 && library.zone === "cards";
        if (!inMenu && overGroups)
            return qsTr("Back");
        if (!inMenu)
            //: Goes to the menu.
            return qsTr("Menu");
        return reader.root === Reading.Home ? qsTr("Quit") : qsTr("Home");
    }

    function accept(): string {
        const inSettings = !inMenu && reader.root === Reading.Settings;
        if (inSettings && reader.settings.focus === 1)
            return reader.settings.pairs ? qsTr("Turn off") : qsTr("Turn on");
        const onLetters = !inMenu && reader.root === Reading.Search && !reader.search.onFound;
        if (!inMenu && reader.root === Reading.Downloads)
            return Words.onDownload(reader, false);
        const onSortings = !inMenu && reader.root === Reading.Library && reader.library.zone !== "cards";
        return inMenu || inSettings || onLetters || onSortings ? qsTr("Choose") : qsTr("Open");
    }

    above: reader.above
    kinds: ({
            grid: grid,
            series: series,
            servers: servers,
            downloads: downloads,
            asking: asking,
            pages: book
        })
    onBackChosen: reader.goBack()

    HomeView {
        id: home

        anchors.fill: parent
        shown: root.reader.root === Reading.Home
        reader: root.reader
        metrics: root.metrics
        covered: root.covered
        footHeight: root.footHeight
    }

    MenuPage {
        id: library

        showing: root.reader.root === Reading.Library ? `library ${root.reader.library.key}` : ""
        content: GridPage {
            reader: root.reader
            view: root.reader.library
            metrics: root.metrics
            focused: !root.covered && !root.inMenu
            ofMenu: true
            footHeight: root.footHeight
        }
    }

    MenuPage {
        showing: root.reader.root === Reading.Search ? "search" : ""
        content: SearchView {
            reader: root.reader
            metrics: root.metrics
            covered: root.covered || root.inMenu
            footHeight: root.footHeight
            hintsRoom: root.metrics.upright && hints.visible ? hints.height : 0
        }
    }

    MenuPage {
        showing: root.reader.root === Reading.Downloads ? "downloads" : ""
        content: Item {
            readonly property alias scroller: all

            DownloadsView {
                id: all

                anchors.fill: parent
                anchors.topMargin: (root.metrics.upright ? 150 : 130) * root.metrics.unit
                anchors.bottomMargin: root.footHeight + (hints.visible ? hints.height : 0)
                clip: true
                reader: root.reader
                metrics: root.metrics
                inSeries: false
                focused: !root.covered && !root.inMenu
            }
        }
    }

    MenuPage {
        showing: root.reader.root === Reading.Settings ? "settings" : ""
        content: SettingsView {
            footHeight: root.footHeight + (hints.visible ? hints.height : 0)
            reader: root.reader
            metrics: root.metrics
            covered: root.covered || root.inMenu
        }
    }

    HomeMenu {
        id: menu

        reader: root.reader
        metrics: root.metrics
        covered: root.covered
        upright: root.metrics.upright
        scrolled: {
            if (home.shown)
                return home.scrolled;
            // The covers of a search never go under the menu, nor those that are sorted.
            const under = root.reader.root === Reading.Library && !root.reader.library.sortings?.length;
            return under ? library.scrolled : 0;
        }
    }

    Hints {
        id: hints

        reader: root.reader
        metrics: root.metrics
        anchors.bottomMargin: root.footHeight
        note: {
            const page = root.reader.root === Reading.Search ? root.reader.search : root.reader.library;
            return Words.trouble(page.trouble ?? "", page.server);
        }
        hints: [
            {
                button: HintBar.Back,
                label: root.back()
            },
            {
                button: HintBar.Accept,
                label: root.accept()
            }
        ]
    }

    Component {
        id: grid

        GridPage {
            reader: root.reader
            view: root.reader.grid
            metrics: root.metrics
            focused: !root.covered
        }
    }

    Component {
        id: series

        SeriesPage {
            reader: root.reader
            metrics: root.metrics
            covered: root.covered
        }
    }

    Component {
        id: downloads

        Item {
            readonly property alias scroller: books
            property string name

            DownloadsView {
                id: books

                anchors.fill: parent
                anchors.topMargin: 130 * root.metrics.unit
                anchors.bottomMargin: hintsOver.visible ? hintsOver.height : 0
                clip: true
                reader: root.reader
                metrics: root.metrics
                inSeries: true
                focused: !root.covered
            }

            Hints {
                id: hintsOver

                reader: root.reader
                metrics: root.metrics
                hints: [
                    {
                        button: HintBar.Back,
                        label: qsTr("Back")
                    },
                    {
                        button: HintBar.Accept,
                        label: Words.onDownload(root.reader, true)
                    }
                ]
            }

            // Kept while the page leaves.
            Component.onCompleted: name = root.reader.downloads.series
        }
    }

    Component {
        id: servers

        ServersPage {
            reader: root.reader
            metrics: root.metrics
            covered: root.covered
        }
    }

    Component {
        id: asking

        AskingView {
            reader: root.reader
            metrics: root.metrics
            covered: root.covered
        }
    }

    Component {
        id: book

        PagesView {
            reader: root.reader
            metrics: root.metrics
            covered: root.covered
        }
    }
}
