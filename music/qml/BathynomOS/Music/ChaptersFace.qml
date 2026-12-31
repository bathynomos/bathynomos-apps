pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// The chapters of the book that is read.
Item {
    id: root

    required property Music music
    required property WindowMetrics metrics

    SongStrip {
        visible: root.metrics.upright
        music: root.music
        metrics: root.metrics
    }

    SongAside {
        visible: !root.metrics.upright
        music: root.music
        metrics: root.metrics
    }

    UiText {
        id: heading

        x: root.metrics.upright ? root.metrics.marginX : 680 * root.metrics.unit
        y: (root.metrics.upright ? 170 : 100) * root.metrics.unit
        metrics: root.metrics
        textStyle: UiText.Title
        text: qsTr("Chapters")
    }

    FocusList {
        id: list

        anchors.left: heading.left
        anchors.leftMargin: -root.metrics.rowPadding
        anchors.top: heading.bottom
        anchors.topMargin: root.metrics.space4
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Touch.used ? 0 : 110 * root.metrics.unit
        width: root.metrics.upright ? parent.width - 2 * x : 1120 * root.metrics.unit
        clip: true
        entries: root.music.reading.chapters ?? 0
        place: root.music.chapterFocus
        preferredHighlightBegin: height / 3
        preferredHighlightEnd: height * 2 / 3

        delegate: ChapterRow {
            required property int index

            width: list.width
            height: Math.max(root.metrics.rowHeight, root.metrics.touchTarget)
            metrics: root.metrics
            chapter: (root.music.reading, root.music.chapterAt(index))
            current: index + 1 === root.music.reading.chapter
            focused: index === root.music.chapterFocus && !Touch.used
            onChosen: root.music.touch(Touching.Chapter, index, 0)
        }
    }
}
