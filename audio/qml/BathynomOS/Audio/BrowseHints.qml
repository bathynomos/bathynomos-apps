import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What the buttons do among what there is to play.
Hints {
    id: root

    readonly property bool onMenu: audio.browse.leaf === Browse.Nothing && audio.browse.inMenu === true

    // What the card that has the focus does.
    function open(): string {
        const browse = audio.browse;
        if (browse.leaf === Browse.Suggestions)
            return qsTr("Add");
        if (browse.leaf === Browse.Nothing && (browse.section === Browse.Home || browse.section === Browse.Podcasts)) {
            const card = audio.rowsOf(browse.section).featured;
            if (card.episode || card.adds)
                return card.adds ? qsTr("Add") : qsTr("Listen");
        }
        return qsTr("Open");
    }

    // What the element that has the focus among what there is to play does.
    function choose(): string {
        if (!onMenu && audio.browse.section === Browse.Downloads && (audio.browse.leaf === Browse.Nothing || audio.browse.leaf === Browse.Kept)) {
            if (audio.keptOnAction)
                return qsTr("Choose");
            const line = audio.keptEdition >= 0 ? audio.keptAt(audio.browse.leaf === Browse.Kept, audio.keptPlace) : {};
            return line.count !== undefined || line.episodes !== undefined ? qsTr("Open") : line.state === "done" ? qsTr("Listen") : "";
        }
        if (onMenu || audio.browse.section === Browse.Home && audio.browse.pages === 0 || audio.browse.leaf === Browse.Nothing && audio.browse.section === Browse.Settings)
            return qsTr("Choose");
        if (audio.browse.tool === Browse.Mix)
            return qsTr("Shuffle");
        if (audio.browse.onTabs || audio.browse.tool !== Browse.NoTool)
            return qsTr("Choose");
        if (audio.browse.leaf === Browse.Nothing && audio.browse.section === Browse.Music && audio.browse.tab === Browse.Songs)
            return qsTr("Listen");
        if (audio.browse.leaf === Browse.Nothing && audio.browse.section === Browse.Search) {
            if (!audio.search.found)
                return qsTr("Choose");
            if ([Found.Songs, Found.Episodes].includes(audio.foundAt(audio.search.row).about))
                return qsTr("Listen");
        }
        if (audio.browse.leaf === Browse.Book) {
            switch (audio.browse.spot) {
            case Browse.Restart:
                return qsTr("Restart");
            case Browse.Mark:
                return qsTr("Choose");
            default:
                return qsTr("Listen");
            }
        }
        if (audio.browse.leaf === Browse.Genre && audio.browse.spot === Browse.Song)
            return open();
        if (![Browse.Album, Browse.Genre, Browse.Playlist, Browse.Podcast].includes(audio.browse.leaf))
            return open();
        switch (audio.browse.spot) {
        case Browse.Shuffle:
            return qsTr("Shuffle");
        case Browse.Download:
            if (audio.browse.state === undefined)
                return qsTr("Download");
            //: Removes the download.
            return audio.browse.state === "done" ? qsTr("Remove") : qsTr("Cancel");
        case Browse.Leave:
            return qsTr("Remove");
        case Browse.More:
            return qsTr("More");
        default:
            return qsTr("Listen");
        }
    }

    // Where the listener goes from there.
    function leave(): string {
        const browse = audio.browse;
        if (browse.leaf !== Browse.Nothing)
            return qsTr("Back");
        if (browse.section === Browse.Home && (onMenu || browse.pages === 0))
            return qsTr("Quit");
        if (onMenu)
            return qsTr("Home");
        //: The bar at the top of the pages.
        return qsTr("Menu");
    }

    hints: {
        const browse = audio.browse;
        const waits = browse.pages === 0 && browse.section === Browse.Home && !onMenu && (audio.awaitingServer || !audio.ready);
        const out = hint(HintBar.Back, leave());
        if (waits)
            return [out];
        //: What can be done with an album or a song.
        const options = browse.hasOptions ? [hint(HintBar.Menu, qsTr("Options"))] : [];
        const chosen = choose();
        return [out, ...options, ...(chosen !== "" ? [hint(HintBar.Accept, chosen)] : [])];
    }
}
