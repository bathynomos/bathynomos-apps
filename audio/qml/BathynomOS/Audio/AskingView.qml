import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// Asks for what the listener's server needs, or for a podcast.
Item {
    id: root

    required property Audio audio
    required property WindowMetrics metrics

    readonly property bool leads: true

    readonly property var view: audio.asking

    AskingPage {
        id: typing

        anchors.fill: parent
        metrics: root.metrics
        entry: root.audio.textEntry
        buttonLabels: root.audio.buttonLabels
        question: root.view.question ?? ""
        server: root.view.server ?? ""
        wrong: root.view.trouble ?? ""
        examples: qsTr("Navidrome, Jellyfin, Audiobookshelf or another server, such as 192.168.1.5 or music.example.org")
        noServer: question === "podcast" ? qsTr("No podcast was found. Check its name, or type the address of its feed.") : qsTr("There is no server of music or audiobooks at this address.")
        waiting: root.view.waiting === true
        onRetyped: text => root.audio.retype(text)
        onAccepted: root.audio.acceptTyping()
        onCancelled: root.audio.cancelTyping()
        onCaretRequested: position => root.audio.placeCaret(position)
        onKeyTouched: (finger, phase, x, y) => root.audio.touchKeyboard(finger, phase, x, y)
    }

    Hints {
        audio: root.audio
        metrics: root.metrics
        hints: [
            // The accents of a letter close first.
            hint(HintBar.Back, root.audio.textEntry.variants.length > 0 ? qsTr("Back") : qsTr("Cancel"))]
    }

    Connections {
        target: root.audio

        function onNudged(direction) {
            typing.nudge(direction);
        }
    }
}
