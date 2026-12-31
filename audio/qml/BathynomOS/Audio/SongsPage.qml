pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// Songs that go together, and what can be done with them.
ItemPage {
    id: root

    required property Audio audio

    readonly property var browse: audio.browse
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
            download.button,
            {
                spot: Browse.Shuffle,
                touched: Touching.Mix,
                icon: KitIcons.path("shuffle"),
                label: qsTr("Shuffle")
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

    readonly property DownloadButton download: DownloadButton {
        browse: root.browse
        downloaded: root.downloaded
    }

    icon: "music-notes-fill"
    actions: buttons
    action: buttons.findIndex(button => button.spot === browse.spot)
    onActions: browse.spot !== Browse.Song
    place: browse.place ?? 0
    lineHeight: Math.max(metrics.rowHeight, metrics.touchTarget)
    onChosen: index => audio.touch(buttons[index].touched, 0, 0)
}
