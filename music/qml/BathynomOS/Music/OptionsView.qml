import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// What can be done with the songs of what has the focus.
OptionsPanel {
    id: root

    required property Music music

    readonly property var options: music.options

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

    buttonLabels: music.buttonLabels
    confirmsRight: music.confirmsRight
    about: options.choices === undefined ? undefined : {
        name: title(),
        details: options.about === "song" ? options.artist ?? "" : Words.songs(options.count),
        cover: options.cover,
        round: options.about === "artist",
        lines: options.choices.map(choice => ({
                    icon: icon(choice),
                    label: label(choice),
                    leads: choice === "album" || choice === "artist"
                }))
    }
    focusIndex: options.focus ?? 0
    noCover: Item {
        NoCover {}
    }
    onChosen: index => music.touch(Touching.Choice, index, 0)
    onClosed: music.goBack()

    Connections {
        target: root.music
        enabled: root.shown

        function onNudged(direction) {
            root.nudge(direction);
        }
    }
}
