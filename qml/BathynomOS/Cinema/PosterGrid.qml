pragma ComponentBehavior: Bound

import QtQuick
import BathynomOS.Design
import BathynomOS.Kit
import BathynomOS.Cinema

// The titles of a page in lines.
PageGrid {
    id: root

    required property Browser browser
    // A title has the focus.
    required property bool focused
    // The page that it is on, which another may already replace.
    required property int page

    entries: browser.edition > 0 ? browser.gridCount() : 0
    place: browser.gridPlace
    captioned: false
    // The hints are under it in an upright window.
    clip: true
    onArranged: columns => browser.setColumns(page, columns)

    delegate: PosterCard {
        id: card

        required property int index

        width: root.cardWidth
        height: Math.round(root.coverShape * width)
        title: root.browser.edition > 0 ? root.browser.gridAt(index) : ({})
        focused: root.focused && index === root.browser.gridPlace
        touched: tap.felt
        metrics: root.metrics

        Tap {
            id: tap

            onTapped: root.browser.touch(Browse.GridCard, 0, card.index)
            onLongPressed: root.browser.hold(Browse.GridCard, 0, card.index)
        }
    }

    // The hints are read over it.
    Rectangle {
        parent: root
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 140 * root.metrics.unit
        visible: !root.metrics.upright
        gradient: Gradient {
            GradientStop {
                position: 0
                color: Qt.alpha(Tokens.bgBase, 0)
            }
            GradientStop {
                position: 0.5
                color: Tokens.bgBase
            }
        }
    }
}
