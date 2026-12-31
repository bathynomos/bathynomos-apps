import QtQuick
import BathynomOS.Kit
import BathynomOS.Audio

SettingsPage {
    id: root

    required property Audio audio

    function details(server: var): string {
        if (server.trouble !== undefined)
            return Words.trouble(server.trouble) + "\n" + server.address;
        //: %1 is an account, and %2 the address of a server.
        return qsTr("Signed in as %1, at %2.").arg(server.person).arg(server.address);
    }

    place: lines.findIndex(line => line.about === audio.browse.setting && (line.server ?? 0) === audio.browse.server)
    focusShown: !audio.browse.inMenu && audio.question === Playing.Nothing && !Updates.open && !Touch.used
    onChosen: index => audio.touch(Touching.Setting, lines[index].about, lines[index].server ?? 0)
    onQuitChosen: audio.quit()

    // Each is `about` a Browse.Setting, and of a `server` when it is about one.
    lines: {
        const lines = [];
        audio.linked.servers.forEach((server, index) => {
            const isRefused = server.trouble === "refused";
            lines.push({
                about: Browse.Server,
                server: index,
                label: server.name,
                details: details(server),
                value: isRefused ? qsTr("Sign in") : qsTr("Sign out")
            });
            if (isRefused)
                lines.push({
                    about: Browse.SignOut,
                    server: index,
                    label: qsTr("Sign out")
                });
        });
        lines.push({
            about: Browse.AnotherServer,
            label: qsTr("Link a server"),
            details: qsTr("Navidrome, Jellyfin, Audiobookshelf or another server, on a computer of your home or elsewhere.")
        });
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
