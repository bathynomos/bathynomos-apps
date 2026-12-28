import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// Asks for what the listener's server needs.
Item {
    id: root

    required property Music music
    required property WindowMetrics metrics

    readonly property bool leads: true

    readonly property var view: music.asking

    AskingPage {
        id: typing

        anchors.fill: parent
        metrics: root.metrics
        entry: root.music.textEntry
        buttonLabels: root.music.buttonLabels
        question: root.view.question ?? ""
        server: root.view.server ?? ""
        wrong: root.view.trouble ?? ""
        examples: qsTr("Navidrome, Jellyfin or another music server, such as 192.168.1.5 or music.example.org")
        noServer: qsTr("There is no music server at this address.")
        waiting: root.view.waiting === true
        onRetyped: text => root.music.retype(text)
        onAccepted: root.music.acceptTyping()
        onCancelled: root.music.cancelTyping()
        onCaretRequested: position => root.music.placeCaret(position)
        onKeyTouched: (finger, phase, x, y) => root.music.touchKeyboard(finger, phase, x, y)
    }

    Hints {
        music: root.music
        metrics: root.metrics
        hints: [
            // The accents of a letter close first.
            hint(HintBar.Back, root.music.textEntry.variants.length > 0 ? qsTr("Back") : qsTr("Cancel"))]
    }

    Connections {
        target: root.music

        function onNudged(direction) {
            typing.nudge(direction);
        }
    }
}
