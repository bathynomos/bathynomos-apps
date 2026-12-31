import QtQuick
import BathynomOS.Kit

// A page of cards in lines, under what stands at its top. All of it scrolls in an
// upright window, but for a bar that stays.
CardGrid {
    id: root

    // Where a bar that stays over the page ends: the cards go by under it. 0 without
    // one.
    property real barEnd: 0
    // Where the cards start, from there.
    property real headHeight: 150 * metrics.unit
    // What the menu takes at the bottom.
    property real footHeight: 0
    // What stands over the cards at the bottom.
    property real overHeight: usualFoot

    readonly property Flickable scroller: root

    anchors.fill: parent
    anchors.topMargin: barEnd + (metrics.upright ? 0 : headHeight - topMargin)
    anchors.bottomMargin: footHeight > 0 ? footHeight : -SafeArea.bottom
    topMargin: metrics.upright ? headHeight : metrics.space4
    bottomMargin: overHeight
    clip: !metrics.upright || barEnd > 0
}
