import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// The search, which finds series on all the shelves.
SearchPage {
    id: root

    required property Reader reader
    // A dialog or the menu has the focus.
    required property bool covered

    readonly property var view: reader.search
    readonly property Flickable scroller: covers
    readonly property bool none: view.count === 0

    text: view.text ?? ""
    typing: !covered && !Touch.used && !view.onFound
    key: view.key ?? 0
    //: What can be looked for.
    placeholder: qsTr("Series")
    held: reader.above !== ""
    nothing: none && view.answered === true && view.trouble === undefined
    offered: none ? "" : qsTr("Recently added")
    onRetyped: text => reader.lookFor(text)
    onTapped: key => reader.choose(0, key)
    onTextChanged: looking.restart()

    // The shelves are asked once nothing is typed for a while.
    Timer {
        id: looking

        interval: Tokens.durationSlow
        onTriggered: root.reader.look()
    }

    Connections {
        target: root.reader

        function onReturned() {
            covers.rise();
        }
    }

    Waiting {
        anchors.centerIn: parent
        metrics: root.metrics
        expected: root.none && root.view.waiting === true
    }

    SeriesGrid {
        id: covers

        // Other series take the place of these.
        readonly property string words: root.view.search ?? ""

        headHeight: root.metrics.space5
        anchors.bottomMargin: 0
        clip: true
        reader: root.reader
        metrics: root.metrics
        focused: !root.covered && root.view.onFound === true
        view: root.view
        seen: root.reader.above === ""
        row: 1
        onWordsChanged: Qt.callLater(reset)
    }
}
