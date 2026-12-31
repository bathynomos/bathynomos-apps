import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

SettingsPage {
    id: root

    required property Audio audio

    readonly property var server: audio.server

    function details(): string {
        if (server.kind === undefined)
            return qsTr("Navidrome, Jellyfin or another music server, on a computer of your home or elsewhere.");
        if (server.trouble !== undefined)
            return Words.trouble(server.trouble) + "\n" + server.address;
        //: %1 is an account, and %2 the address of a server.
        return qsTr("Signed in as %1, at %2.").arg(server.name).arg(server.address);
    }

    place: lines.findIndex(line => line.about === audio.browse.setting)
    focusShown: !audio.browse.inMenu && audio.question === Playing.Nothing && !Updates.open && !Touch.used
    onChosen: index => audio.touch(Touching.Setting, lines[index].about, 0)
    onQuitChosen: audio.quit()

    // Each is `about` a Browse.Setting.
    lines: {
        const lines = [
            {
                about: Browse.Server,
                label: qsTr("Music server"),
                details: details(),
                //: No server is linked yet.
                value: server.kind ?? qsTr("Link")
            }
        ];
        if (audio.browse.offersDrives)
            lines.push({
                about: Browse.Drives,
                label: qsTr("USB drives"),
                details: qsTr("The system decides whether Audio can play what is on a drive."),
                value: audio.browse.mayReadDrives ?
                //: Whether the application may read the USB drives.
                qsTr("Allowed") :
                //: Whether the application may read the USB drives.
                qsTr("Not allowed")
            });
        if (audio.browse.offersMobileData)
            lines.push({
                about: Browse.MobileData,
                //: Whether the downloads may use it.
                label: qsTr("Downloads on mobile data"),
                value: audio.browse.usesMobileData ?
                //: Whether the downloads may use mobile data.
                qsTr("Allowed", "downloads") :
                //: Whether the downloads may use mobile data.
                qsTr("Not allowed", "downloads")
            });
        if (audio.browse.offersUpdates)
            lines.push({
                about: Browse.Updates,
                //: The newer versions of the application.
                label: qsTr("Updates"),
                details: UpdateWords.details(),
                value: UpdateWords.state()
            });
        if (audio.browse.offersHistory)
            lines.push({
            about: Browse.History,
            label: qsTr("Keep my history"),
            on: audio.browse.keepsHistory === true
        }, {
            about: Browse.EraseHistory,
            label: qsTr("Erase history")
        });
        return lines;
    }
}
