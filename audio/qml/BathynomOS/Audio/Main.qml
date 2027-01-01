pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What there is to play, the song that plays, and what stands over them.
Item {
    id: root

    required property Audio audio

    readonly property WindowMetrics metrics: WindowMetrics {
        // Of what the bars of the system leave.
        viewWidth: root.width - SafeArea.left - SafeArea.right
        viewHeight: root.height - SafeArea.top - SafeArea.bottom
    }
    readonly property bool upright: metrics.upright
    readonly property var browse: audio.browse
    // Something stands over the pages.
    readonly property bool covered: audio.question !== Playing.Nothing || options.shown || looks.shown || choice.shown || Updates.open

    // The keys stand for the buttons of a controller.
    function button(key: int): int {
        switch (key) {
        case Qt.Key_Up:
            return Playing.Up;
        case Qt.Key_Down:
            return Playing.Down;
        case Qt.Key_Left:
            return Playing.Left;
        case Qt.Key_Right:
            return Playing.Right;
        case Qt.Key_Return:
            return Playing.Confirm;
        case Qt.Key_Escape:
            return Playing.Back;
        case Qt.Key_Space:
            return Playing.Action;
        case Qt.Key_Tab:
            return Playing.Menu;
        default:
            return -1;
        }
    }

    onUprightChanged: audio.setUpright(upright)
    Component.onCompleted: audio.setUpright(upright)

    // Whether the key is for the text of the search.
    function search(event: var): bool {
        if (audio.browse.section !== Browse.Search || audio.browse.leaf !== Browse.Nothing || audio.onPlayer || covered)
            return false;
        const text = LetterKeys.after(audio.search.text, event.key, event.text);
        if (text === audio.search.text)
            return false;
        audio.lookFor(text);
        return true;
    }

    focus: true
    Keys.onPressed: event => {
        if (Updates.open) {
            if (!event.isAutoRepeat)
                Updates.press(event.key);
            return;
        }
        if (audio.typing) {
            if (!event.isAutoRepeat)
                audio.typeKey(event.key, event.text, true);
            return;
        }
        if (search(event))
            return;
        const pressed = button(event.key);
        if (pressed >= 0 && !event.isAutoRepeat)
            audio.press(pressed);
    }
    Keys.onReleased: event => {
        if (audio.typing && !event.isAutoRepeat)
            audio.typeKey(event.key, event.text, false);
        const released = button(event.key);
        if (released >= 0 && !event.isAutoRepeat)
            audio.release(released);
    }

    Window.onActiveChanged: {
        if (!Window.active)
            audio.letKeysGo();
    }

    Connections {
        target: root.audio

        function onConfirmed() {
            Motion.pressed();
        }

        function onNudged(direction) {
            if (!root.audio.typing && !root.covered)
                push.play(direction);
        }
    }

    FrameAnimation {
        running: root.audio.ticking
        onTriggered: root.audio.tick()
    }

    Item {
        anchors.fill: parent
        enabled: !root.covered
        transform: Nudge {
            id: push

            metrics: root.metrics
        }

        // What there is to play, and the song that plays or a question of the server
        // over all of it.
        Navigation {
            anchors.fill: parent
            anchors.leftMargin: SafeArea.left
            anchors.topMargin: SafeArea.top
            anchors.rightMargin: SafeArea.right
            anchors.bottomMargin: SafeArea.bottom
            metrics: root.metrics
            above: root.audio.typing ? "asking" : root.audio.onPlayer ? "player" : ""
            kinds: ({
                    asking: asking,
                    player: player
                })
            onBackChosen: root.audio.goBack()

            Pages {
                id: pages

                anchors.fill: parent
                audio: root.audio
                metrics: root.metrics
                barHeight: bar.wanted ? bar.height + root.metrics.space3 : 0
            }

            // The pages leave under it, down to the menu of an upright window or to the
            // edge, and the hints are read over it.
            Rectangle {
                readonly property real under: pages.menuHeight > 0 ? 0 : SafeArea.bottom

                anchors.bottom: parent.bottom
                anchors.bottomMargin: pages.menuHeight - under
                x: -SafeArea.left
                width: parent.width + SafeArea.left + SafeArea.right
                height: (root.upright ? pages.footOver(0) : 140 * root.metrics.unit) + under
                // A finger sees what goes by up to the edge of an upright window.
                visible: !(root.upright && Touch.used)
                gradient: Gradient {
                    GradientStop {
                        position: 0
                        color: Qt.alpha(Tokens.bgBase, 0)
                    }
                    GradientStop {
                        position: 0.3
                        color: Tokens.bgBase
                    }
                }
            }

            // At the bottom, over the menu of an upright window.
            Item {
                id: foot

                x: root.metrics.marginX
                width: parent.width - 2 * x
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.bottomMargin: pages.menuHeight + (root.upright ? root.metrics.space3 : root.metrics.space4)

                Behavior on anchors.bottomMargin {
                    NumberAnimation {
                        duration: Tokens.durationSlow
                        easing.type: Tokens.easingMove
                    }
                }

                PlayingBar {
                    id: bar

                    readonly property bool wanted: root.audio.song.title !== undefined

                    anchors.bottom: parent.bottom
                    // Not as it leaves.
                    enabled: wanted
                    audio: root.audio
                    metrics: root.metrics
                    visible: opacity > 0
                    // The hints of a question are there in an upright window.
                    opacity: wanted && !(root.upright && (root.audio.question !== Playing.Nothing || Updates.open)) ? 1 : 0

                    CrossFade on opacity {}
                }

                Notice {
                    anchors.bottom: parent.bottom
                    audio: root.audio
                    metrics: root.metrics
                }
            }

            BrowseHints {
                anchors.bottomMargin: root.metrics.marginBottom + (root.upright ? pages.menuHeight + pages.barHeight : 0)
                audio: root.audio
                metrics: root.metrics
            }
        }
    }

    Component {
        id: asking

        AskingView {
            audio: root.audio
            metrics: root.metrics
        }
    }

    Component {
        id: player

        PlayerPage {
            audio: root.audio
            metrics: root.metrics
        }
    }

    // Off the bars of the system.
    component Inset: Item {
        anchors.fill: parent
        anchors.leftMargin: SafeArea.left
        anchors.topMargin: SafeArea.top
        anchors.rightMargin: SafeArea.right
        anchors.bottomMargin: SafeArea.bottom
    }

    OptionsView {
        id: options

        anchors.fill: parent
        audio: root.audio
        metrics: root.metrics
    }

    LooksPanel {
        id: looks

        anchors.fill: parent
        audio: root.audio
        metrics: root.metrics
    }

    ChoiceView {
        id: choice

        anchors.fill: parent
        audio: root.audio
        metrics: root.metrics
    }

    component Question: QuestionDialog {
        id: question

        // A Playing.Question.
        required property int about

        metrics: root.metrics
        buttonLabels: root.audio.buttonLabels
        confirmsRight: root.audio.confirmsRight
        shown: root.audio.question === about
        focusIndex: root.audio.questionFocus
        onTapped: answer => root.audio.touch(Touching.Answer, answer, 0)

        Connections {
            target: root.audio
            enabled: question.shown

            function onNudged(direction) {
                question.nudge(direction);
            }
        }
    }

    Inset {
        Question {
            about: Playing.Quitting
            title: qsTr("Quit Audio?")
            details: root.audio.playing ? qsTr("Playback stops.") : ""
            answers: [qsTr("Cancel"), qsTr("Quit")]
        }

        Question {
            about: Playing.OpeningDrives
            title: qsTr("Play what is on this USB drive?")
            details: qsTr("Then allow Audio to access files, in the settings that open.")
            answers: [qsTr("Not now"),
                //: Lets the application read the drive.
                qsTr("Allow")]
        }

        Question {
            about: Playing.ErasingHistory
            title: qsTr("Erase history?")
            details: ""
            answers: [qsTr("Cancel"), qsTr("Erase")]
        }

        Question {
            about: Playing.SigningOut
            readonly property var server: root.audio.linked.servers[root.audio.browse.server]

            //: %1 is a server.
            title: qsTr("Sign out of %1?").arg(server?.name ?? "")
            details: server?.plays ? qsTr("Playback stops. Your music and your audiobooks stay on the server. The downloads are removed.") : qsTr("Your music and your audiobooks stay on the server. The downloads are removed.")
            answers: [qsTr("Cancel"), qsTr("Sign out")]
        }

        Question {
            about: Playing.LeavingPodcast
            //: %1 is a podcast.
            title: qsTr("Remove %1?").arg(root.audio.podcastAt(root.browse.podcast ?? -1).title ?? "")
            details: qsTr("Its downloads are removed too.")
            answers: [qsTr("Cancel"), qsTr("Remove")]
        }

        Question {
            about: Playing.RemovingDownloads
            title: qsTr("Remove %n download(s)?", "", root.audio.removed)
            details: qsTr("To listen away from home, download again.")
            answers: [qsTr("Cancel"),
                //: Removes the download.
                qsTr("Remove")]
        }

        UpdatesDialog {
            application: "Audio"
            metrics: root.metrics
            buttonLabels: root.audio.buttonLabels
            confirmsRight: root.audio.confirmsRight
        }

        UpdateNotice {
            anchors.right: parent.right
            anchors.rightMargin: root.metrics.marginX
            y: 146 * root.metrics.unit
            atHome: !root.audio.onPlayer && !root.audio.typing && pages.onMenu && root.browse.section === Browse.Home && !root.covered
            metrics: root.metrics
        }
    }
}
