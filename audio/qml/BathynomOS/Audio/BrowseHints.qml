import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// What the buttons do among what there is to play.
Hints {
    id: root

    readonly property var browse: audio.browse
    readonly property bool onMenu: browse.leaf === Browse.Nothing && browse.inMenu === true

    // What the card that has the focus does.
    function open(): string {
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
        if (!onMenu && browse.section === Browse.Downloads && (browse.leaf === Browse.Nothing || browse.leaf === Browse.Kept)) {
            if (audio.keptOnAction)
                return qsTr("Choose");
            const line = audio.keptEdition >= 0 ? audio.keptAt(browse.leaf === Browse.Kept, audio.keptPlace) : {};
            return line.count !== undefined || line.episodes !== undefined ? qsTr("Open") : line.state === "done" ? qsTr("Listen") : "";
        }
        if (onMenu || browse.section === Browse.Home && browse.pages === 0 || browse.leaf === Browse.Nothing && browse.section === Browse.Settings)
            return qsTr("Choose");
        if (browse.tool === Browse.Mix)
            return qsTr("Shuffle");
        if (browse.onTabs || browse.tool !== Browse.NoTool)
            return qsTr("Choose");
        if (browse.leaf === Browse.Nothing && browse.section === Browse.Music && browse.tab === Browse.Songs)
            return qsTr("Listen");
        if (browse.leaf === Browse.Nothing && browse.section === Browse.Search) {
            if (!audio.search.found)
                return qsTr("Choose");
            if ([Found.Songs, Found.Episodes].includes(audio.foundAt(audio.search.row).about))
                return qsTr("Listen");
        }
        if (browse.leaf === Browse.Book) {
            switch (browse.spot) {
            case Browse.Restart:
                return qsTr("Restart");
            case Browse.Mark:
                return qsTr("Choose");
            default:
                return qsTr("Listen");
            }
        }
        if (browse.leaf === Browse.Genre && browse.spot === Browse.Song)
            return open();
        if (![Browse.Album, Browse.Genre, Browse.Playlist, Browse.Podcast].includes(browse.leaf))
            return open();
        switch (browse.spot) {
        case Browse.Shuffle:
            return qsTr("Shuffle");
        case Browse.Download:
            if (browse.state === undefined)
                return qsTr("Download");
            //: Removes the download.
            return browse.state === "done" ? qsTr("Remove") : qsTr("Cancel");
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
