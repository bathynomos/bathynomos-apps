pragma ComponentBehavior: Bound

import QtQuick
import Hearth.Design
import Hearth.Kit
import Hearth.Reader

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
        return inMenu || inSettings || onLetters ? qsTr("Choose") : qsTr("Open");
    }

    above: reader.above
    kinds: ({
            grid: grid,
            series: series,
            servers: servers,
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
            // The covers of a search never go under the menu.
            return root.reader.root === Reading.Library ? library.scrolled : 0;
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
