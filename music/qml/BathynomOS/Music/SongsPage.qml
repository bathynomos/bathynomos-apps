pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Music

// Songs that go together, and what can be done with them.
ItemPage {
    id: root

    required property Music music

    readonly property var browse: music.browse
    // Said of all of them once they are here, in the gender of what holds them.
    required property string downloaded

    // By their `Browse.Spot`, with what a finger touches.
    readonly property var buttons: {
        const all = [
            {
                spot: Browse.Listen,
                touched: Touching.Listen,
                icon: Icons.path("play"),
                label: qsTr("Listen")
            },
            {
                spot: Browse.Shuffle,
                touched: Touching.Mix,
                icon: KitIcons.path("shuffle"),
                label: qsTr("Shuffle")
            },
            {
                spot: Browse.Download,
                touched: Touching.Download,
                icon: Icons.path(downloadIcon()),
                label: downloadLabel(),
                progress: DownloadWords.going(browse.state) ? browse.progress ?? 0 : undefined
            },
            {
                spot: Browse.More,
                touched: Touching.More,
                icon: KitIcons.path("dots-three"),
                //: Opens what else can be done with an album.
                label: qsTr("More")
            }
        ];
        return all.filter(action => action.spot !== Browse.Download || browse.downloadable === true);
    }

    // The name under it tells the state, rather than what it does.
    function downloadIcon(): string {
        switch (browse.state) {
        case undefined:
            return "download-simple";
        case "done":
            return "check";
        default:
            return "x";
        }
    }

    function downloadLabel(): string {
        if (browse.state === undefined)
            //: Copies songs from the server, to listen to them without it.
            return qsTr("Download");
        if (browse.state === "done")
            return downloaded;
        return DownloadWords.going(browse.state) ? DownloadWords.progress(browse) : qsTr("Cancel");
    }

    // What is in the way of a download.
    function trouble(): string {
        return DownloadWords.stuck(browse.state) ? DownloadWords.progress(browse) : "";
    }

    icon: "music-notes-fill"
    actions: buttons
    action: buttons.findIndex(button => button.spot === browse.spot)
    onActions: browse.spot !== Browse.Song
    place: browse.place ?? 0
    lineHeight: Math.max(metrics.rowHeight, metrics.touchTarget)
    onChosen: index => music.touch(buttons[index].touched, 0, 0)
}
