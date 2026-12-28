import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Cinema

// The options of what has the focus: a title, an episode or a season.
OptionsPanel {
    id: root

    required property Browser browser

    function icon(choice: int): string {
        switch (choice) {
        case Browse.MarkWatched:
            return Icons.path("check");
        case Browse.MarkUnwatched:
            return KitIcons.path("arrow-counter-clockwise");
        default:
            return Icons.path("x");
        }
    }

    function describe(title: var): var {
        const part = title.ofSeason ? WatchWords.season(title.season) : title.episodeName;
        return {
            name: part ?? title.name,
            details: part === undefined ? "" : title.name,
            cover: title.poster,
            lines: browser.optionChoices().map(choice => ({
                        icon: icon(choice),
                        label: WatchWords.choice(choice)
                    }))
        };
    }

    about: browser.options < 0 ? undefined : describe(browser.optionAbout())
    focusIndex: browser.options
    coverShape: 1.5
    onChosen: index => browser.touch(Browse.Answer, 0, index)
    onClosed: browser.touchBack()
}
