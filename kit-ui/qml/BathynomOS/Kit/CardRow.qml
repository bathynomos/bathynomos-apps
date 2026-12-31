import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Cards side by side.
FocusList {
    required property Metrics metrics
    required property real cardWidth
    // The card it starts with, as those before it are shown elsewhere.
    property int first: 0

    // The margin the cards were placed with.
    property real placed

    orientation: ListView.Horizontal
    spacing: metrics.homeTileGap
    leftMargin: metrics.marginX
    rightMargin: metrics.marginX
    // The card before the one that has the focus stays in sight.
    preferredHighlightBegin: metrics.marginX + cardWidth + spacing
    preferredHighlightEnd: width - metrics.marginX
    // The first card stays under its title when the window turns.
    onLeftMarginChanged: {
        if (contentX < 1 - placed)
            contentX = -leftMargin;
        placed = leftMargin;
    }
}
