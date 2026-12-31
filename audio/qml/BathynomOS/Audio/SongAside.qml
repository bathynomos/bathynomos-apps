import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// The song that plays, on the left of its words or of the queue.
Column {
    id: root

    required property Audio audio
    required property WindowMetrics metrics

    x: 120 * metrics.unit
    y: 190 * metrics.unit
    width: 440 * metrics.unit

    Cover {
        width: parent.width
        height: width
        metrics: root.metrics
        cover: root.audio.song.cover ?? ""
        icon: Words.icon(root.audio.song)
    }

    UiText {
        width: parent.width
        topPadding: root.metrics.space5
        elide: Text.ElideRight
        metrics: root.metrics
        textStyle: UiText.Heading
        text: root.audio.song.title ?? ""
    }

    UiText {
        width: parent.width
        elide: Text.ElideRight
        metrics: root.metrics
        color: Tokens.textSecondary
        text: root.audio.song.artist ?? ""
    }

    Item {
        width: parent.width
        height: root.metrics.space5
    }

    ProgressBar {
        width: parent.width
        height: root.metrics.sliderTrack
        audio: root.audio
    }

    Item {
        width: parent.width
        height: root.metrics.space5
    }

    ToggleButton {
        anchors.horizontalCenter: parent.horizontalCenter
        audio: root.audio
        metrics: root.metrics
    }
}
