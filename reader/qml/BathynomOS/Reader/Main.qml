import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Reader

// The multimedia pages, to try how they move on a phone. Not for a release.
Rectangle {
    id: root

    required property Reader reader

    readonly property WindowMetrics metrics: WindowMetrics {
        viewWidth: root.width - SafeArea.left - SafeArea.right
        viewHeight: root.height - SafeArea.top - SafeArea.bottom
    }
    readonly property var media: [
        {
            key: "films",
            name: qsTr("Films"),
            icon: "film-strip"
        },
        {
            key: "series",
            name: qsTr("Series"),
            icon: "monitor-play"
        },
        {
            key: "music",
            name: qsTr("Music"),
            icon: "music-notes"
        },
        {
            key: "podcasts",
            name: qsTr("Podcasts"),
            icon: "microphone"
        },
        {
            key: "books",
            name: qsTr("Books and comics"),
            icon: "book-open"
        }]
    // -1 on the home.
    property int medium: -1
    // The page that was open last is seen until it is out of sight.
    property int shown: 0
    property real over: medium < 0 ? 0 : 1

    color: Tokens.bgBase
    focus: true
    onMediumChanged: {
        if (medium >= 0)
            shown = medium;
    }
    Keys.onEscapePressed: goBack()

    function goBack(): void {
        if (medium >= 0)
            medium = -1;
        else
            Window.window.close();
    }

    Connections {
        target: root.reader

        // The gesture of the system.
        function onNudged(): void {
            root.goBack();
        }
    }

    Behavior on over {
        NumberAnimation {
            duration: Tokens.durationSlow
            easing.type: Tokens.easingMove
        }
    }

    Item {
        id: room

        anchors.fill: parent
        anchors.leftMargin: SafeArea.left
        anchors.topMargin: SafeArea.top
        anchors.rightMargin: SafeArea.right

        Item {
            width: parent.width
            height: parent.height
            x: -0.3 * width * root.over
            visible: root.over < 1
            enabled: root.medium < 0

            TrialHome {
                id: home

                anchors.fill: parent
                metrics: root.metrics
                media: root.media
                onChosen: medium => root.medium = medium
            }

            TopShade {
                metrics: root.metrics
                scrolled: home.contentY - home.originY + home.topMargin
            }

            UiText {
                x: root.metrics.marginX
                y: 52 * root.metrics.unit
                metrics: root.metrics
                textStyle: UiText.Title
                text: qsTr("Multimedia")
            }

            ActionPill {
                anchors.right: parent.right
                anchors.rightMargin: root.metrics.marginX
                y: 36 * root.metrics.unit
                metrics: root.metrics
                label: qsTr("Measure")
                focused: false
                current: true
                onTapped: Touch.measure()
            }
        }

        Rectangle {
            width: parent.width
            height: parent.height
            x: width * (1 - root.over)
            visible: root.over > 0
            enabled: root.medium >= 0
            color: Tokens.bgBase

            Loader {
                id: page

                anchors.fill: parent
                active: root.over > 0 || root.medium >= 0
                sourceComponent: TrialPage {
                    metrics: root.metrics
                    held: TrialShelf.held(root.media[root.shown].key)
                }
            }

            TopShade {
                metrics: root.metrics
                scrolled: (page.item as TrialPage)?.scrolled ?? 0
            }

            BackButton {
                id: back

                wanted: root.medium >= 0
                metrics: root.metrics
                onChosen: root.medium = -1
            }

            UiText {
                x: root.metrics.marginX + back.width + root.metrics.space4
                y: 52 * root.metrics.unit
                metrics: root.metrics
                textStyle: UiText.Title
                text: root.media[root.shown].name
            }
        }
    }
}
