import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// How fast a book is read, or when it stops by itself.
OptionsPanel {
    id: root

    required property Audio audio

    readonly property var choice: audio.choice
    readonly property var reading: audio.reading

    buttonLabels: audio.buttonLabels
    confirmsRight: audio.confirmsRight
    about: choice.count === undefined ? undefined : {
        name: choice.speed ? qsTr("Speed") : qsTr("Timer"),
        details: choice.speed || !(reading.timer > 0) ? "" : Words.left(reading.wait),
        lines: Array.from({
            length: choice.count
        }, (_, index) => ({
                    icon: index === choice.chosen ? Icons.path("check") : "",
                    label: choice.speed ? Words.speed(audio.speedAt(index)) : Words.timer(audio.timerAt(index))
                }))
    }
    focusIndex: choice.focus ?? 0
    onChosen: index => audio.touch(Touching.Value, index, 0)
    onClosed: audio.goBack()

    Connections {
        target: root.audio
        enabled: root.shown

        function onNudged(direction) {
            root.nudge(direction);
        }
    }
}
