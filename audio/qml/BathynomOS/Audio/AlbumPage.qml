pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Audio

// An album and its songs.
SongsPage {
    id: root

    readonly property int albumAt: browse.album ?? -1
    readonly property var album: audio.edition, audio.albumAt(albumAt)

    item: ({
            name: Words.title(album),
            facts: Words.about(album),
            covers: album.cover ? [album.cover] : [],
            trouble: download.trouble
        })
    //: Said of an album.
    downloaded: qsTr("Downloaded")
    entries: album.count ?? 0

    delegate: Item {
        id: cell

        required property int index

        width: GridView.view.cellWidth
        height: GridView.view.cellHeight

        RowFrame {
            id: row

            readonly property var song: (root.audio.edition, root.audio.song, root.audio.songOf(root.albumAt, cell.index))

            // Its words are where those of the page are.
            x: -root.metrics.rowPadding
            width: cell.GridView.view.cardWidth + 2 * root.metrics.rowPadding
            height: parent.height
            metrics: root.metrics
            leadingWidth: root.metrics.iconRow
            textHeight: names.height
            focused: root.browse.spot === Browse.Song && root.browse.song === cell.index && !Touch.used

            Tap {
                id: tap

                onTapped: root.audio.touch(Touching.Song, cell.index, 0)
                onLongPressed: root.audio.hold(Touching.Song, cell.index, 0)
            }

            Veil {
                shown: tap.felt
                radius: row.radius
            }

            Icon {
                anchors.left: parent.left
                anchors.leftMargin: root.metrics.rowPadding
                anchors.verticalCenter: parent.verticalCenter
                visible: row.song.playing === true
                name: "speaker-high"
                size: root.metrics.iconRow
                asynchronous: true
                color: Tokens.textPrimary
            }

            UiText {
                anchors.left: parent.left
                anchors.leftMargin: root.metrics.rowPadding
                anchors.verticalCenter: parent.verticalCenter
                visible: row.song.playing !== true
                metrics: root.metrics
                color: Tokens.textTertiary
                text: row.song.number ?? ""
            }

            Column {
                id: names

                anchors.left: parent.left
                anchors.leftMargin: row.contentX
                anchors.right: mark.visible ? mark.left : length.left
                anchors.rightMargin: root.metrics.space4
                anchors.verticalCenter: parent.verticalCenter

                UiText {
                    width: parent.width
                    metrics: root.metrics
                    elide: Text.ElideRight
                    text: row.song.title ?? ""
                }

                UiText {
                    width: parent.width
                    visible: text !== ""
                    metrics: root.metrics
                    textStyle: UiText.Caption
                    color: Tokens.textSecondary
                    elide: Text.ElideRight
                    text: row.song.artist ?? ""
                }
            }

            Icon {
                id: mark

                anchors.right: length.left
                anchors.rightMargin: root.metrics.space3
                anchors.verticalCenter: parent.verticalCenter
                visible: row.song.downloaded === true
                name: "download-simple"
                size: root.metrics.chevronSize
                asynchronous: true
                color: Tokens.textSecondary
            }

            UiText {
                id: length

                anchors.right: more.left
                anchors.rightMargin: more.visible ? 0 : root.metrics.rowPadding
                anchors.verticalCenter: parent.verticalCenter
                metrics: root.metrics
                textStyle: UiText.Label
                color: Tokens.textSecondary
                text: row.song.length > 0 ? Clock.time(row.song.length) : ""
                font.features: ({
                        "tnum": 1
                    })
            }

            MoreButton {
                id: more

                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                metrics: root.metrics
                onChosen: root.audio.hold(Touching.Song, cell.index, 0)
            }
        }
    }
}
