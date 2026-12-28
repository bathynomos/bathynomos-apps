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
    readonly property Flickable scroller: covers
    readonly property string name: view.category ?? Words.onDrives()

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
            covers.rise();
        }
    }

    SeriesGrid {
        id: covers

        footHeight: root.footHeight
        reader: root.reader
        metrics: root.metrics
        focused: root.focused
        view: root.view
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
                label: qsTr("Open")
            };
            return root.view.count > 0 ? [back, open] : [back];
        }
    }
}
