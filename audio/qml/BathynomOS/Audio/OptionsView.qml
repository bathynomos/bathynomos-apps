import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What can be done with the songs of what has the focus.
OptionsPanel {
    id: root

    required property Audio audio

    readonly property var options: audio.options

    function icon(choice: string): string {
        switch (choice) {
        case "next":
            return KitIcons.path("skip-forward");
        case "queue":
            return KitIcons.path("queue");
        case "list":
            return Icons.path("plus");
        case "unlist":
            return Icons.path("x");
        case "download":
            return Icons.path("download-simple");
        case "cancel":
            return Icons.path("x");
        case "remove":
            return Icons.path("trash");
        case "mark":
            return Icons.path("check");
        case "unmark":
            return KitIcons.path("arrow-counter-clockwise");
        case "podcast":
            return KitIcons.path("microphone");
        case "album":
            return Icons.path("disc");
        default:
            return Icons.path("user");
        }
    }

    function label(choice: string): string {
        switch (choice) {
        case "next":
            //: Plays an album or a song after the one that plays.
            return qsTr("Play next");
        case "queue":
            return qsTr("Add to the queue");
        case "list":
            return qsTr("Add to my list");
        case "unlist":
            return qsTr("Remove from my list");
        case "download":
            //: Copies songs from the server, to listen to them without it.
            return qsTr("Download");
        case "cancel":
            return qsTr("Cancel the download");
        case "remove":
            return qsTr("Remove the download");
        case "mark":
            return qsTr("Mark listened");
        case "unmark":
            //: Takes back that an episode was heard.
            return qsTr("Mark not listened");
        case "podcast":
            return qsTr("See the podcast");
        case "album":
            return qsTr("See the album");
        default:
            return qsTr("See the artist");
        }
    }

    function title(): string {
        switch (options.about) {
        case "playlist":
            return Words.playlist(options);
        case "album":
            return Words.title(options);
        default:
            return options.title ?? "";
        }
    }

    buttonLabels: audio.buttonLabels
    confirmsRight: audio.confirmsRight
    about: options.choices === undefined ? undefined : {
        name: title(),
        details: options.about === "song" || options.about === "episode" ? options.artist ?? "" : Words.songs(options.count),
        cover: options.cover,
        round: options.about === "artist",
        lines: options.choices.map(choice => ({
                    icon: icon(choice),
                    label: label(choice),
                    leads: ["album", "artist", "podcast"].includes(choice)
                }))
    }
    focusIndex: options.focus ?? 0
    noCover: Item {
        NoCover {
            icon: root.options.about === "episode" ? "microphone-fill" : "music-notes-fill"
        }
    }
    onChosen: index => audio.touch(Touching.Choice, index, 0)
    onClosed: audio.goBack()

    Connections {
        target: root.audio
        enabled: root.shown

        function onNudged(direction) {
            root.nudge(direction);
        }
    }
}
