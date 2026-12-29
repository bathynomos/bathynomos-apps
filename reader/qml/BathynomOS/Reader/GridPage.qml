import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// All the series of a library.
Item {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool focused
    // As Reader has the grids.
    required property var view
    // A page of the menu, whose entry says what it is, and which takes this at the
    // bottom.
    property bool ofMenu: false
    property real footHeight: 0

    readonly property bool ready: view.count > 0 || !view.waiting
    // There is something to sort it by, over the covers.
    readonly property bool sorted: (view.sortings?.length ?? 0) > 0
    readonly property bool grouped: (view.groups ?? 0) > 0
    // In an upright window, the groups and their covers take each other's place.
    readonly property bool inGroups: grouped && metrics.upright && view.zone !== "cards"
    // The library starts by its titles when it is opened again.
    readonly property Flickable scroller: grouped ? null : covers
    readonly property string name: view.category ?? Words.onDrives()
    // Nothing goes under what is at its top.
    readonly property bool apart: sorted
    readonly property string sorting: view.sortings?.[view.sorting] ?? ""
    // Whose covers these are.
    readonly property string group: (reader.edition, reader.groupAt(view.place ?? 0, view.group ?? 0)).name ?? ""

    // Empty until a choice is offered, which changes no cover.
    property string sortedBefore: ""

    onSortingChanged: {
        if (sortedBefore !== "") {
            Qt.callLater(groups.reset);
            Qt.callLater(covers.reset);
        }
        sortedBefore = sorting;
    }
    onGroupChanged: Qt.callLater(covers.reset)

    Waiting {
        anchors.centerIn: parent
        metrics: root.metrics
        expected: root.view.waiting === true && root.view.count === 0
    }

    UiText {
        anchors.centerIn: parent
        width: Math.min(root.metrics.readingWidth, parent.width - 2 * root.metrics.marginX)
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        visible: !root.view.waiting && root.view.count === 0
        metrics: root.metrics
        color: Tokens.textSecondary
        text: {
            if (root.view.trouble !== undefined)
                return Words.trouble(root.view.trouble, root.view.server);
            return qsTr("There is nothing to read here yet.");
        }
    }

    Connections {
        target: root.reader
        enabled: root.ofMenu

        function onReturned() {
            if (root.inGroups)
                groups.rise();
            else
                covers.rise();
        }
    }

    LibrarySortings {
        id: sortings

        x: root.metrics.marginX
        y: (root.metrics.upright ? 146 : 134) * root.metrics.unit
        visible: root.sorted
        reader: root.reader
        metrics: root.metrics
        focused: root.focused && root.view.zone === "sortings"
        view: root.view
    }

    LibraryGroups {
        id: groups

        // The margin of the covers is under its end.
        z: 1
        x: root.metrics.marginX
        width: root.metrics.upright ? root.width - 2 * root.metrics.marginX : 420 * root.metrics.unit
        anchors.top: sortings.bottom
        anchors.topMargin: root.metrics.space2
        anchors.bottom: parent.bottom
        anchors.bottomMargin: root.footHeight
        visible: root.grouped && (root.inGroups || !root.metrics.upright)
        reader: root.reader
        metrics: root.metrics
        focused: root.focused && root.view.zone === "groups"
        view: root.view
    }

    // The way back to the groups, which says whose covers these are.
    ActionPill {
        id: whose

        x: root.metrics.marginX
        anchors.top: sortings.bottom
        anchors.topMargin: root.metrics.space2
        visible: root.grouped && root.metrics.upright && !root.inGroups
        metrics: root.metrics
        focused: false
        icon: Icons.path("caret-left")
        label: root.group || Words.unknown(root.view)
        onTapped: root.reader.choose(1, root.view.sorting)
    }

    Item {
        anchors.fill: parent
        anchors.leftMargin: root.grouped && !root.metrics.upright ? groups.width + root.metrics.space4 : 0
        anchors.topMargin: {
            if (!root.sorted)
                return 0;
            const over = whose.visible ? whose : sortings;
            return over.y + over.height + (whose.visible ? root.metrics.space2 : 0);
        }
        visible: !root.inGroups
        clip: root.sorted

        SeriesGrid {
            id: covers

            seen: !root.ofMenu || root.reader.above === ""
            headHeight: root.sorted ? root.metrics.space4 : 150 * root.metrics.unit
            footHeight: root.footHeight
            reader: root.reader
            metrics: root.metrics
            focused: root.focused && root.view.zone === "cards"
            view: root.view
        }
    }

    Hints {
        visible: !root.ofMenu && (!Touch.used || note !== "")
        reader: root.reader
        metrics: root.metrics
        note: root.view.count > 0 ? Words.trouble(root.view.trouble ?? "", root.view.server) : ""
        hints: {
            const back = {
                button: HintBar.Back,
                label: qsTr("Back")
            };
            const open = {
                button: HintBar.Accept,
                label: root.view.zone === "cards" ? qsTr("Open") : qsTr("Choose")
            };
            return root.view.count > 0 ? [back, open] : [back];
        }
    }
}
