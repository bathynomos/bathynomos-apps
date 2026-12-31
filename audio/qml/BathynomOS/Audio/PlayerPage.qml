pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// The song that plays: its cover, its words, or what comes after it.
Item {
    id: root

    required property Audio audio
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
        switch (root.audio.focus) {
        case Playing.List:
            return root.audio.listed ? qsTr("Remove from my list") : qsTr("Add to my list");
        case Playing.Shuffle:
            //: Plays the songs in the order of the album again.
            return root.audio.shuffled ? qsTr("Play in order") : qsTr("Shuffle");
        case Playing.ToPrevious:
            //: The song before.
            return qsTr("Previous");
        case Playing.ToNext:
            //: The song after.
            return qsTr("Next");
        case Playing.Repeat:
            if (root.audio.repeating === Playing.RepeatOff)
                return qsTr("Repeat");
            //: Repeats a single song.
            return root.audio.repeating === Playing.RepeatAll ? qsTr("Repeat one") : qsTr("Stop repeating");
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
            cover: root.audio.song.cover ?? ""
            // Words fill the other faces.
            veil: root.audio.face === Playing.Cover ? 0.6 : 0.65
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
                audio: root.audio
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Words
            content: WordsFace {
                audio: root.audio
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Chapters
            content: ChaptersFace {
                audio: root.audio
                metrics: root.faceMetrics
            }
        }

        Face {
            about: Playing.Queue
            content: QueueFace {
                audio: root.audio
                metrics: root.faceMetrics
            }
        }
    }

    component Face: MenuPage {
        // A Playing.Face.
        required property int about

        showing: root.audio.face === about ? "open" : ""
    }

    Hints {
        id: hints

        audio: root.audio
        metrics: root.metrics
        hints: {
            const back = hint(HintBar.Back, qsTr("Back"));
            switch (root.audio.face) {
            case Playing.Words:
                return [hint(HintBar.Action, qsTr("Cover")), back,
                    //: Goes on from the line of the song that is chosen.
                    hint(HintBar.Accept, root.audio.onLine ? qsTr("Listen from here") : toggle)];
            case Playing.Chapters:
                return [back, hint(HintBar.Accept, qsTr("Listen"))];
            case Playing.Queue:
                if (root.audio.upcoming === 0)
                    return [back];
                return [back, hint(HintBar.Accept, root.audio.onRemoval ? qsTr("Remove from the queue") : qsTr("Listen"))];
            default:
                const words = root.audio.leadsToWords ? [hint(HintBar.Action, qsTr("Lyrics"))] : [];
                return [...words, back, hint(HintBar.Accept, root.act())];
            }
        }
    }
}
