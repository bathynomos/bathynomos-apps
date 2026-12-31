import QtQuick
import BathynomOS.Design
import BathynomOS.Audio

// How much of the song has played.
Rectangle {
    id: root

    required property Audio audio
    // To the pixel: less would draw the window again for nothing, all along the song.
    readonly property real reached: {
        const pixels = width * Screen.devicePixelRatio;
        if (audio.length <= 0 || pixels <= 0)
            return 0;
        return Math.round(Math.min(1, audio.position / audio.length) * pixels) / pixels;
    }

    radius: height / 2
    color: Qt.alpha(Tokens.textPrimary, 0.28)

    Rectangle {
        width: Math.max(parent.height, root.reached * parent.width)
        height: parent.height
        radius: parent.radius
        color: Tokens.accent
    }
}
