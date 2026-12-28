import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// Asks for what a server needs.
Item {
    id: root

    required property Reader reader
    required property WindowMetrics metrics
    required property bool covered

    readonly property var view: reader.asking
    readonly property bool leads: true

    AskingPage {
        id: typing

        anchors.fill: parent
        metrics: root.metrics
        entry: root.reader.textEntry
        buttonLabels: root.reader.buttonLabels
        question: root.view.question ?? ""
        server: root.view.server ?? ""
        byMail: root.view.byMail === true
        wrong: root.view.trouble ?? ""
        examples: qsTr("Komga, Kavita, Jellyfin or an OPDS catalogue, such as 192.168.1.5 or comics.example.org")
        noServer: qsTr("There is no server of comics or novels at this address.")
        waiting: root.view.waiting === true
        covered: root.covered
        onRetyped: text => root.reader.retype(text)
        onAccepted: root.reader.acceptTyping()
        onCancelled: root.reader.cancelTyping()
        onCaretRequested: position => root.reader.placeCaret(position)
        onKeyTouched: (finger, phase, x, y) => root.reader.touchKeyboard(finger, phase, x, y)
    }

    Hints {
        reader: root.reader
        metrics: root.metrics
        hints: [
            {
                button: HintBar.Back,
                label: root.reader.textEntry.variants.length > 0 ? qsTr("Back") : qsTr("Cancel")
            }
        ]
    }

    Connections {
        target: root.reader

        function onNudged(direction) {
            typing.nudge(direction);
        }
    }
}
