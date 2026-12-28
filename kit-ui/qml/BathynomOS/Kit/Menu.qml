pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// The menu over a home: the settings on the left, the search and the pages in the
// middle, and the time. In an upright window, the pages are at the bottom, under
// the thumb.
Item {
    id: root

    required property Metrics metrics
    // What tells each entry from the others is its `place`, a number of the application:
    // that of the settings, that of the search, and for each page an object with also
    // its `icon` and its `name`.
    required property int settings
    required property int search
    required property var pages
    // There is something to look for.
    property bool searches: true
    // The place of the entry that has the focus, or -1, and that of the open page.
    required property int focusedPlace
    required property int openPlace
    // What the settings are behind, in place of their icon.
    property Component face: null

    property bool upright: false

    // How far down the page is under it.
    property real scrolled: 0

    // Where the page starts under what is at the top.
    readonly property real headHeight: start.y + start.height
    // What the pages take at the bottom of an upright window.
    readonly property real footHeight: upright ? 148 * metrics.unit : 0
    // How wide they are there together, and each of them.
    readonly property real uprightWidth: width - 2 * metrics.space3
    readonly property real entryWidth: uprightWidth / Math.max(1, pages.length)

    readonly property Item focusedPage: Array.from(line.children).find(entry => entry.focused === true) ?? null

    signal chosen(int place)

    component Entry: MenuEntry {
        required property int place

        metrics: root.metrics
        focused: root.focusedPlace === place
        current: root.openPlace === place
        onChosen: root.chosen(place)
    }
    component SearchEntry: Entry {
        place: root.search
        icon: "magnifying-glass"
    }

    anchors.fill: parent

    // The pages slide to have it in the middle when there are too many of them.
    function follow(): void {
        if (focusedPage === null)
            return;
        const wanted = focusedPage.x + (focusedPage.width - middle.width) / 2;
        middle.contentX = Math.max(0, Math.min(wanted, middle.contentWidth - middle.width));
    }

    onFocusedPageChanged: follow()

    TopShade {
        visible: root.upright
        metrics: root.metrics
        scrolled: root.scrolled
    }

    Item {
        id: start

        x: root.metrics.marginX
        y: 34 * root.metrics.unit
        width: height
        height: (root.upright ? 88 : 60) * root.metrics.unit

        Entry {
            place: root.settings
            anchors.fill: parent
            // Around the face, which is on the margin.
            anchors.margins: root.face !== null ? -6 * root.metrics.unit : 0
            disc: root.upright && root.face === null
            icon: root.face === null ? "gear-six" : ""
            reach: (root.upright || root.face !== null ? 14 : 20) * root.metrics.unit

            Loader {
                anchors.centerIn: parent
                width: start.width
                height: start.height
                sourceComponent: root.face
            }
        }
    }

    Rectangle {
        anchors.top: parent.bottom
        anchors.topMargin: -root.footHeight
        x: -SafeArea.left
        width: parent.width + SafeArea.left + SafeArea.right
        height: root.footHeight + SafeArea.bottom
        visible: root.footHeight > 0
        color: Tokens.bgElevated

        // Nothing under it is touched.
        Tap {
            gesturePolicy: TapHandler.ReleaseWithinBounds
        }
    }

    Flickable {
        id: middle

        readonly property real from: start.x + start.width + root.metrics.space3
        readonly property real to: clock.x - root.metrics.space3

        x: root.upright ? root.metrics.space3 : Math.max(from, Math.min((root.width - width) / 2, to - width))
        y: root.upright ? root.height - root.footHeight + root.metrics.space3 : start.y
        width: root.upright ? root.uprightWidth : Math.min(contentWidth, to - from)
        height: root.upright ? root.footHeight : start.height
        contentWidth: line.width
        interactive: contentWidth > width
        clip: interactive
        boundsBehavior: Flickable.DragOverBounds
        boundsMovement: Flickable.StopAtBounds
        contentItem.transform: Stretch {
            view: middle
        }

        Glide {
            id: glide

            view: middle
        }

        onWidthChanged: root.follow()
        onContentWidthChanged: root.follow()

        Behavior on contentX {
            enabled: !middle.dragging && !middle.moving && !glide.running

            NumberAnimation {
                duration: Tokens.durationSlow
                easing.type: Easing.OutCubic
            }
        }

        Row {
            id: line

            spacing: root.upright ? 0 : root.metrics.space1

            SearchEntry {
                visible: !root.upright && root.searches
            }

            Repeater {
                // Not the pages themselves, which would make all of them again.
                model: root.pages.length

                Entry {
                    required property int index

                    readonly property var page: root.pages[index] ?? {}

                    place: page.place ?? -1
                    text: page.name ?? ""
                    icon: page.icon ?? ""
                    stacked: root.upright
                    width: root.upright ? Math.max(root.entryWidth, implicitWidth) : implicitWidth
                }
            }
        }
    }

    SearchEntry {
        id: end

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.marginX
        anchors.verticalCenter: start.verticalCenter
        visible: root.upright && root.searches
        disc: true
        reach: 14 * root.metrics.unit
    }

    UiText {
        id: clock

        property date now: new Date()

        anchors.right: parent.right
        anchors.rightMargin: root.metrics.marginX
        anchors.verticalCenter: start.verticalCenter
        // A phone shows it itself.
        visible: !root.upright
        text: now.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
        metrics: root.metrics
        font.pixelSize: root.metrics.clockSize

        Timer {
            interval: 1000
            repeat: true
            running: clock.visible
            triggeredOnStart: true
            onTriggered: clock.now = new Date()
        }
    }
}
