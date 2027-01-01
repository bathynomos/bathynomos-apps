import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What the buttons do. A finger needs none, and what stands over the pages has its
// own.
HintBar {
    id: root

    required property Audio audio

    // What pauses the song, or has it go on.
    readonly property string toggle: audio.playing ? qsTr("Pause") : qsTr("Listen")

    function hint(button: int, label: string): var {
        return {
            button: button,
            label: label
        };
    }

    anchors.right: parent.right
    anchors.rightMargin: metrics.marginX
    visible: !Touch.used && audio.question === Playing.Nothing && audio.options.choices === undefined && audio.panel.sheet === undefined && audio.choice.count === undefined && !Updates.open
    buttonLabels: audio.buttonLabels
    confirmsRight: audio.confirmsRight
}
