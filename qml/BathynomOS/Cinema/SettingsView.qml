import QtQuick
import BathynomOS.Kit
import BathynomOS.Cinema

// What the viewer likes: the settings, under their name.
SettingsPage {
    id: root

    required property Browser browser

    readonly property var viewer: browser.edition > 0 ? browser.viewer() : ({})

    SettingWords {
        id: words
    }

    title: viewer.name || qsTr("Settings")
    place: browser.setting
    focusShown: browser.menu < 0 && !Touch.used
    onChosen: index => browser.touch(Browse.SettingLine, 0, index)
    onQuitChosen: browser.left()

    lead: Avatar {
        width: parent.height
        address: root.viewer.picture ?? ""
    }

    lines: {
        if (browser.edition === 0)
            return [];
        const settings = Array.from({
            length: browser.settingCount()
        }, (_, index) => browser.settingAt(index));
        return [...settings.map(setting => ({
                    label: words.name(setting.setting),
                    value: words.value(setting),
                    on: setting.on
                })),
            {
                label: browser.linked ? qsTr("Change account") : qsTr("Link a film server")
            }];
    }
}
