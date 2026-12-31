pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// The song that plays: its cover, its words, or what comes after it.
Item {
    id: root

    required property Music music
    required property WindowMetrics metrics

    readonly property bool overPicture: true
    // It is laid out for 16:9 when it lies down: a window that is higher, as that of a
    // tablet, leaves some room over it and under it.
    readonly property WindowMetrics faceMetrics: WindowMetrics {
        viewWidth: root.metrics.viewWidth
        viewHeight: root.metrics.upright ? root.metrics.viewHeight : Math.min(root.metrics.viewHeight, viewWidth * 9 / 16)
    }

    // What the focused element beside the cover does.
    function act(): string {
        switch (root.music.focus) {
        case Playing.Shuffle:
            //: Plays the songs in the order of the album again.
            return root.music.shuffled ? qsTr("Play in order") : qsTr("Shuffle");
        case Playing.Backward:
            return qsTr("Back 15 seconds");
        case Playing.Forward:
            return qsTr("Forward 30 seconds");
        case Playing.ToPrevious:
            //: The song before.
            return qsTr("Previous");
        case Playing.ToNext:
            //: The song after.
            return qsTr("Next");
        case Playing.Repeat:
            if (root.music.repeating === Playing.RepeatOff)
                return qsTr("Repeat");
            //: Repeats a single song.
            return root.music.repeating === Playing.RepeatAll ? qsTr("Repeat one") : qsTr("Stop repeating");
        case Playing.ToWords:
        case Playing.ToQueue:
        case Playing.ToChapters:
            return qsTr("Open");
        case Playing.ToSpeed:
        case Playing.ToTimer:
            return qsTr("Choose");
        default:
            return hints.toggle;
        }
    }

    Bleed {
        Backdrop {
            anchors.fill: parent
            cover: root.music.song.cover ?? ""
        }
    }

    // In the middle of a window wider than 16:9.
    Item {
        anchors.centerIn: parent
        width: Math.min(root.metrics.viewWidth, height * 16 / 9)
        height: root.faceMetrics.viewHeight

        Face {
            about: Playing.Cover
            content: CoverFace {
                music: root.music
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Words
            content: WordsFace {
                music: root.music
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Chapters
            content: ChaptersFace {
                music: root.music
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Queue
            content: QueueFace {
                music: root.music
                metrics: root.faceMetrics
            }
        }
    }

    component Face: MenuPage {
        // A Playing.Face.
        required property int about

        showing: root.music.face === about ? "open" : ""
    }

    Hints {
        id: hints

        music: root.music
        metrics: root.metrics
        hints: {
            const back = hint(HintBar.Back, qsTr("Back"));
            switch (root.music.face) {
            case Playing.Words:
                return [hint(HintBar.Action, qsTr("Cover")), back,
                    //: Goes on from the line of the song that is chosen.
                    hint(HintBar.Accept, root.music.onLine ? qsTr("Listen from here") : toggle)];
            case Playing.Chapters:
                return [back, hint(HintBar.Accept, qsTr("Listen"))];
            case Playing.Queue:
                if (root.music.upcoming === 0)
                    return [back];
                return [back, hint(HintBar.Accept, root.music.onRemoval ? qsTr("Remove from the queue") : qsTr("Listen"))];
            default:
                const words = root.music.leadsToWords ? [hint(HintBar.Action, qsTr("Lyrics"))] : [];
                return [...words, back, hint(HintBar.Accept, root.act())];
            }
        }
    }
}
