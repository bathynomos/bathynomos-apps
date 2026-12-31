import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// The cover in large, and beside it, what the song is and what can be done.
Item {
    id: root

    required property Audio audio
    required property WindowMetrics metrics

    readonly property bool upright: metrics.upright
    // What a round button has around its icon, which is on the margin.
    readonly property real overhang: 20 * metrics.unit
    readonly property bool isBook: audio.reading.chapter !== undefined
    // Of an upright window: under the way back, over the hints, and what the cover can
    // take between them.
    readonly property real above: 190 * metrics.unit
    readonly property real end: height - (Touch.used ? 0 : 100 * metrics.unit)
    readonly property real room: end - above - column.height - 2 * metrics.space6
    readonly property string chapter: {
        if (!isBook || audio.reading.chapters < 2)
            return "";
        //: "Chapter 9 of 47".
        return qsTr("Chapter %1 of %2").arg(audio.reading.chapter).arg(audio.reading.chapters);
    }

    // Beside the way back.
    UiText {
        x: 160 * root.metrics.unit
        y: 78 * root.metrics.unit - height / 2
        width: parent.width - 2 * x
        visible: root.upright
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        metrics: root.metrics
        textStyle: UiText.Label
        text: root.isBook ? root.chapter : root.audio.song.album ?? ""
    }

    Cover {
        id: cover

        x: root.upright ? (parent.width - width) / 2 : 170 * root.metrics.unit
        y: root.upright ? root.above : 120 * root.metrics.unit
        width: root.upright ? Math.min(parent.width - 2 * root.metrics.marginX, root.room) : 700 * root.metrics.unit
        height: width
        metrics: root.metrics
        cover: root.audio.song.cover ?? ""
        icon: Words.icon(root.audio.song)
    }

    UiText {
        id: nextLabel

        anchors.left: cover.left
        anchors.top: cover.bottom
        anchors.topMargin: root.metrics.space6
        visible: !root.upright && !root.isBook && root.audio.next !== ""
        metrics: root.metrics
        textStyle: UiText.Label
        color: Tokens.textTertiary
        text: qsTr("Up next")
    }

    UiText {
        anchors.left: nextLabel.right
        anchors.leftMargin: root.metrics.space3
        anchors.right: cover.right
        anchors.verticalCenter: nextLabel.verticalCenter
        visible: nextLabel.visible
        elide: Text.ElideRight
        metrics: root.metrics
        textStyle: UiText.Label
        color: Tokens.textSecondary
        text: root.audio.next
    }

    Column {
        id: column

        x: root.upright ? root.metrics.marginX : 980 * root.metrics.unit
        y: root.upright ? (cover.y + cover.height + root.end - height) / 2 : cover.y + (cover.height - height) / 2
        width: root.upright ? parent.width - 2 * x : 770 * root.metrics.unit

        UiText {
            width: parent.width
            visible: !root.upright
            elide: Text.ElideRight
            metrics: root.metrics
            textStyle: UiText.Label
            color: Tokens.textSecondary
            text: {
                if (root.isBook)
                    return root.chapter;
                const song = root.audio.song;
                //: Where a song is among those that play.
                const place = qsTr("%1 of %2").arg(song.place).arg(song.count);
                //: %1 is an album, and %2 is "3 of 12".
                return song.album ? qsTr("%1 · %2").arg(song.album).arg(place) : place;
            }
        }

        Item {
            width: parent.width
            height: words.height

            Column {
                id: words

                width: parent.width - (listing.visible ? listing.width + root.metrics.space3 : 0)

                UiText {
                    width: parent.width
                    topPadding: root.upright ? 0 : root.metrics.space3
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    metrics: root.metrics
                    textStyle: root.upright ? UiText.Title : UiText.Display
                    text: root.audio.song.title ?? ""
                }

                UiText {
                    width: parent.width
                    topPadding: root.upright ? root.metrics.space2 : root.metrics.space3
                    visible: text !== ""
                    elide: Text.ElideRight
                    metrics: root.metrics
                    textStyle: UiText.Heading
                    color: Tokens.textSecondary
                    text: root.audio.song.artist ?? ""
                }
            }

            RoundButton {
                id: listing

                // Its icon ends where the bar does.
                x: parent.width - width + root.overhang
                y: (parent.height - height) / 2
                visible: !root.isBook
                metrics: root.metrics
                icon: Icons.path(root.audio.listed ? "check" : "plus")
                focused: root.audio.focus === Playing.List
                onChosen: root.audio.touch(Touching.Control, Playing.List, 0)
            }
        }

        Item {
            width: parent.width
            height: root.upright ? root.metrics.space6 : root.metrics.space7
        }

        ProgressBar {
            id: bar

            width: parent.width
            height: root.metrics.sliderTrack
            audio: root.audio

            Rectangle {
                id: knob

                readonly property bool focused: root.audio.focus === Playing.Bar && !Touch.used

                x: bar.reached * bar.width - width / 2
                // Not an anchor, which rounds to a logical pixel.
                y: (parent.height - height) / 2
                width: root.metrics.sliderKnob
                height: width
                radius: width / 2
                color: Tokens.accent
                transform: Lift {
                    target: knob
                    focused: knob.focused
                    focusScale: Tokens.knobScale
                }

                FocusRing {
                    visible: knob.focused
                    metrics: root.metrics
                    targetRadius: knob.radius
                }
            }

            MultiPointTouchArea {
                function slide(points: var, left: bool): void {
                    root.audio.slide(Math.min(Math.max(0, points[0].x / width), 1), left);
                }

                anchors.centerIn: parent
                width: parent.width
                height: 88 * root.metrics.unit
                maximumTouchPoints: 1
                mouseEnabled: false
                onPressed: points => slide(points, false)
                onUpdated: points => slide(points, false)
                onReleased: points => slide(points, true)
                onCanceled: root.audio.cancelSlide()
            }
        }

        Item {
            width: parent.width
            height: elapsed.height + root.metrics.space3

            Time {
                id: elapsed

                anchors.bottom: parent.bottom
                text: Clock.time(root.audio.position)
            }

            Time {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                visible: root.isBook
                text: root.isBook ? Words.left(root.audio.reading.left) : ""
            }

            Time {
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                text: root.audio.length > 0 ? Clock.time(root.audio.length) : ""
            }
        }

        Item {
            width: parent.width
            height: root.metrics.space5
        }

        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            // From one side to the other in an upright window.
            spacing: root.upright ? (column.width + 2 * root.overhang - playButton.width - 4 * shuffleButton.width) / 4 : root.metrics.space4

            Button {
                id: shuffleButton

                visible: !root.isBook
                icon: KitIcons.path("shuffle")
                focused: root.audio.focus === Playing.Shuffle
                onChosen: root.audio.touch(Touching.Control, Playing.Shuffle, 0)
                on: root.audio.shuffled
            }

            Button {
                icon: KitIcons.path("skip-back-fill")
                focused: root.audio.focus === Playing.ToPrevious
                onChosen: root.audio.touch(Touching.Control, Playing.ToPrevious, 0)
            }

            Button {
                id: playButton

                icon: root.audio.playing ? KitIcons.path("pause") : Icons.path("play")
                focused: root.audio.focus === Playing.Play
                onChosen: root.audio.touch(Touching.Control, Playing.Play, 0)
                main: true
                implicitWidth: (root.upright ? 152 : 128) * root.metrics.unit
            }

            Button {
                icon: KitIcons.path("skip-forward")
                focused: root.audio.focus === Playing.ToNext
                onChosen: root.audio.touch(Touching.Control, Playing.ToNext, 0)
                held: !root.audio.canSkip
            }

            Button {
                visible: !root.isBook
                icon: KitIcons.path(root.audio.repeating === Playing.RepeatOne ? "repeat-once" : "repeat")
                focused: root.audio.focus === Playing.Repeat
                onChosen: root.audio.touch(Touching.Control, Playing.Repeat, 0)
                on: root.audio.repeating !== Playing.RepeatOff
            }
        }

        Item {
            width: parent.width
            height: root.metrics.space6
        }

        Loader {
            anchors.horizontalCenter: parent.horizontalCenter
            sourceComponent: root.isBook ? bookWays : songWays
        }
    }

    Component {
        id: songWays

        Row {
            spacing: root.metrics.space4

            WayPill {
                visible: root.audio.leadsToWords
                metrics: root.metrics
                icon: KitIcons.path("microphone-stage")
                focused: root.audio.focus === Playing.ToWords
                onChosen: root.audio.touch(Touching.Control, Playing.ToWords, 0)
                text: qsTr("Lyrics")
            }

            WayPill {
                metrics: root.metrics
                icon: KitIcons.path("queue")
                focused: root.audio.focus === Playing.ToQueue
                onChosen: root.audio.touch(Touching.Control, Playing.ToQueue, 0)
                text: qsTr("Queue")
            }
        }
    }

    Component {
        id: bookWays

        Row {
            spacing: root.metrics.space4

            WayPill {
                visible: root.audio.reading.chapters > 1
                metrics: root.metrics
                icon: KitIcons.path("list-bullets")
                focused: root.audio.focus === Playing.ToChapters
                onChosen: root.audio.touch(Touching.Control, Playing.ToChapters, 0)
                text: qsTr("Chapters")
            }

            WayPill {
                metrics: root.metrics
                icon: KitIcons.path("gauge")
                focused: root.audio.focus === Playing.ToSpeed
                onChosen: root.audio.touch(Touching.Control, Playing.ToSpeed, 0)
                text: Words.speed(root.audio.reading.speed ?? 1)
            }

            WayPill {
                readonly property var reading: root.audio.reading

                metrics: root.metrics
                icon: KitIcons.path("moon")
                focused: root.audio.focus === Playing.ToTimer
                onChosen: root.audio.touch(Touching.Control, Playing.ToTimer, 0)
                text: {
                    if (reading.timer === undefined)
                        //: What stops a book after a while, for the listener who falls asleep.
                        return qsTr("Timer");
                    if (reading.timer === 0)
                        return qsTr("End of the chapter");
                    return Words.wait(reading.wait ?? 0);
                }
            }
        }
    }

    component Button: RoundButton {
        anchors.verticalCenter: parent.verticalCenter
        metrics: root.metrics
    }

    component Time: UiText {
        metrics: root.metrics
        textStyle: UiText.Label
        color: Tokens.textSecondary
        font.features: ({
                "tnum": 1
            })
    }
}
