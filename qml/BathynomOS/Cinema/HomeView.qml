pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Cinema

// The pages of the menu that have rows of titles: one takes the place of another.
Fading {
    id: root

    required property Browser browser
    // As Browser.titleAt() describes it.
    required property var title
    required property WindowMetrics metrics
    // What the menu takes at the bottom.
    required property real footHeight

    readonly property var feature: browser.edition > 0 ? browser.feature() : ({})

    function heading(row: var): string {
        switch (row.about) {
        case Browse.Started:
            //: Films and series that the viewer has not finished.
            return qsTr("Continue watching");
        case Browse.Together:
            //: Films that neither the viewer nor %1, someone else, has watched.
            return qsTr("For you and %1").arg(row.subject);
        case Browse.New:
            return qsTr("Recently added");
        case Browse.OnConsole:
            //: Films and series copied from the server.
            return qsTr("Downloaded");
        case Browse.OnDrive:
            //: Films and series of a drive plugged into the device.
            return qsTr("On the USB drive");
        case Browse.Like:
            //: %1 is the title of a film or a series.
            return qsTr("Because you watched %1").arg(row.subject);
        case Browse.Genre:
            return row.subject;
        case Browse.ShortFilms:
            //: Films that do not last long.
            return qsTr("For a short evening");
        case Browse.NeverWatched:
            return qsTr("Never watched");
        case Browse.WatchedLongAgo:
            //: Films and series that the viewer watched long ago.
            return qsTr("Watch again");
        case Browse.AllFilms:
            return qsTr("All films");
        case Browse.AllSeries:
            return qsTr("All series");
        default:
            return "";
        }
    }

    function rowAt(index: int): var {
        if (browser.edition === 0)
            return {};
        const row = browser.rowAt(index);
        return {
            heading: heading(row),
            count: row.count,
            column: index === browser.row ? browser.column : browser.columnOf(index),
            wide: row.about === Browse.Started
        };
    }

    Passage {
        // What scrolls goes on under the bar of the system.
        anchors.fill: parent
        anchors.leftMargin: -SafeArea.left
        anchors.topMargin: -SafeArea.top
        anchors.rightMargin: -SafeArea.right
        covers: root.metrics.upright
        showing: root.browser.edition > 0 && root.shown ? String(root.browser.page) : ""

        Scene {
            id: scene

            ready: page.ready

            Rectangle {
                anchors.fill: parent
                visible: root.metrics.upright
                color: Tokens.bgBase
            }

            Item {
                anchors.fill: parent
                anchors.leftMargin: SafeArea.left
                anchors.topMargin: SafeArea.top
                anchors.rightMargin: SafeArea.right

                RowsPage {
                    id: page

                    anchors.fill: parent
                    metrics: root.metrics
                    focused: root.browser.menu < 0
                    entries: root.browser.edition > 0 ? root.browser.rowCount() : 0
                    place: root.browser.row
                    rowAt: root.rowAt
                    item: TitleWords.item(root.title)
                    itemKey: root.title.id ?? ""
                    icon: Icons.path("play")
                    label: root.feature.playable ? WatchWords.action(root.feature) : qsTr("Open")
                    footHeight: root.footHeight
                    seen: scene.arrived
                    onChosen: root.browser.touch(Browse.Feature, 0, 0)

                    card: Loader {
                        id: card

                        required property int index

                        readonly property int line: ListView.view?.line ?? 0
                        readonly property bool focused: ListView.view?.lit === true && index === ListView.view.place
                        readonly property var title: root.browser.edition > 0 ? root.browser.titleAt(line, index) : ({})

                        width: ListView.view?.cardWidth ?? 0
                        height: ListView.view?.height ?? 0
                        sourceComponent: ListView.view?.wide === true ? started : poster

                        Tap {
                            id: tap

                            onTapped: root.browser.touch(Browse.TitleCard, card.line, card.index)
                            onLongPressed: root.browser.hold(Browse.TitleCard, card.line, card.index)
                        }

                        Component {
                            id: poster

                            PosterCard {
                                title: card.title
                                focused: card.focused
                                touched: tap.felt
                                metrics: root.metrics
                            }
                        }

                        Component {
                            id: started

                            StartedCard {
                                title: card.title
                                started: root.browser.edition > 0 ? root.browser.startedAt(card.index) : ({})
                                focused: card.focused
                                touched: tap.felt
                                metrics: root.metrics
                            }
                        }
                    }
                }

                TopShade {
                    visible: root.metrics.upright
                    metrics: root.metrics
                    scrolled: page.scrolled
                }
            }
        }
    }
}
