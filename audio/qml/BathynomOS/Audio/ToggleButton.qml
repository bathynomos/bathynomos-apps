import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// Stops the song that plays, or goes on with it, for a finger: the buttons have A for
// it.
RoundButton {
    required property Audio audio

    visible: Touch.used
    icon: audio.playing ? KitIcons.path("pause") : Icons.path("play")
    focused: false
    // What is under it is not touched.
    alone: true
    onChosen: audio.toggle()
}
