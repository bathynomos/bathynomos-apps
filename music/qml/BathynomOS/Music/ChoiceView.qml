import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// How fast a book is read, or when it stops by itself.
OptionsPanel {
    id: root

    required property Music music

    readonly property var choice: music.choice
    readonly property var reading: music.reading

    buttonLabels: music.buttonLabels
    confirmsRight: music.confirmsRight
    about: choice.count === undefined ? undefined : {
        name: choice.speed ? qsTr("Speed") : qsTr("Timer"),
        details: choice.speed || !(reading.timer > 0) ? "" : Words.left(reading.wait),
        lines: Array.from({
            length: choice.count
        }, (_, index) => ({
                    icon: index === choice.chosen ? Icons.path("check") : "",
                    label: choice.speed ? Words.speed(music.speedAt(index)) : Words.timer(music.timerAt(index))
                }))
    }
    focusIndex: choice.focus ?? 0
    onChosen: index => music.touch(Touching.Value, index, 0)
    onClosed: music.goBack()

    Connections {
        target: root.music
        enabled: root.shown

        function onNudged(direction) {
            root.nudge(direction);
        }
    }
}
