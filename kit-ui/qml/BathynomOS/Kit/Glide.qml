import QtQuick
import BathynomOS.Design
import BathynomOS.Kit

// Has a view follow the finger, and go on alone after it, as those of Android.
// The view finds that a finger drags it, and when that ends. Its own way of following
// moves at the times when the screen tells the finger, which are not those of the
// pictures; its own way of going on starts at half of the speed of the finger and
// brakes at once. A view goes one way.
FrameAnimation {
    id: root

    required property Flickable view

    property bool across: false
    // A finger moves the view, threw it, or sent it back to its start.
    readonly property bool slides: view.moving || running || lift.running
    // It follows the finger that is on the screen, rather than go on alone.
    property bool follows: false
    // The view lost that finger, and hears no other move of it.
    property bool lost: false
    // How far it went already, in whole pixels of the screen.
    property real gone: 0
    // Where it left the view.
    property real last: 0
    // Where the finger pulls the view from, which may be past its end.
    property real pulledFrom: 0
    // It has hit the end of the view, and comes back to it.
    property bool back: false
    // The finger that is on the view stopped it.
    property bool caught: false
    // The view starts its own way of going on, which this one replaces.
    property bool replaces: false

    // It is among the `Sliding.views`.
    property bool counted: false

    readonly property Fling fling: Fling {}

    function count(slides: bool): void {
        if (slides === counted)
            return;
        counted = slides;
        Sliding.views += slides ? 1 : -1;
    }

    onSlidesChanged: count(slides)
    Component.onDestruction: count(false)

    function here(): real {
        return across ? view.contentX : view.contentY;
    }

    function place(to: real): void {
        if (across)
            view.contentX = to;
        else
            view.contentY = to;
    }

    // How far the view is past its end.
    function pulled(): real {
        return across ? view.horizontalOvershoot : view.verticalOvershoot;
    }

    // How far a place is past the ends of the view.
    function past(at: real): real {
        const first = across ? view.originX - view.leftMargin : view.originY - view.topMargin;
        const length = across ? view.contentWidth + view.leftMargin + view.rightMargin - view.width : view.contentHeight + view.topMargin + view.bottomMargin - view.height;
        return at < first ? at - first : Math.max(0, at - first - Math.max(0, length));
    }

    function wholePixels(way: real): real {
        const ratio = view.Screen.devicePixelRatio;
        return Math.round(way * ratio) / ratio;
    }

    // How far the finger went: the content goes the other way than what is seen of it.
    function travel(): real {
        const travel = Touch.travel();
        return -(across ? travel.x : travel.y);
    }

    // Sends the view back to its start.
    function rise(): void {
        halt();
        view.cancelFlick();
        lift.restart();
    }

    readonly property NumberAnimation lift: NumberAnimation {
        target: root.view
        property: "contentY"
        to: root.view.originY - root.view.topMargin
        duration: Tokens.durationSlow
        easing.type: Tokens.easingMove
    }

    // The view does not follow the finger any more, even if it is still there.
    function letGo(): void {
        if (follows) {
            follows = false;
            lost = true;
            Touch.letGo();
        }
        stop();
    }

    // The view would start again from where the finger found it.
    readonly property Binding deaf: Binding {
        target: root.view
        property: "interactive"
        value: false
        when: root.lost
    }

    // The view stays where it is, or at its end.
    function halt(): void {
        letGo();
        lift.stop();
        const over = pulled();
        // A view that stops at its bounds tells the bound.
        if (over !== 0)
            place(here() - (view.boundsMovement === Flickable.StopAtBounds ? 0 : over));
    }

    // Something else moves the view.
    function yieldView(): void {
        letGo();
        lift.stop();
        if (pulled() !== 0)
            view.returnToBounds();
    }

    // What is over the view may have taken the press, which then did not stop it.
    function calm(): void {
        if (view.flicking)
            view.cancelFlick();
    }

    function follow(): void {
        across = view.draggingHorizontally;
        const heard = travel();
        if (!Touch.follow(view))
            return;
        gone = travel();
        // The view waits for the finger to go some way, and forgets all of it. One
        // that was caught follows the whole way already.
        const waited = Application.styleHints.startDragDistance;
        const missed = caught ? gone - heard : Math.sign(gone) * Math.max(0, Math.abs(gone) - waited);
        const over = pulled();
        // What is past the end goes half as far as the finger.
        pulledFrom = here() + missed + (view.boundsMovement === Flickable.StopAtBounds ? 2 * over : over);
        follows = true;
        pull(0);
        restart();
    }

    // Moves the view as far as the finger went since it follows it.
    function pull(way: real): void {
        const to = pulledFrom + way;
        const over = past(to);
        place(wholePixels(to - (view.boundsBehavior & Flickable.DragOverBounds ? over / 2 : over)));
        last = here();
    }

    // The view stays past its end until the next picture, from where it comes back.
    function hold(over: real): void {
        if (running && back)
            place(last + over);
    }

    // The finger has left the view.
    function start(across: bool): void {
        follows = false;
        stop();
        root.across = across;
        replaces = Touch.isFinger();
        if (!replaces)
            return;
        const over = pulled();
        back = over !== 0;
        last = here();
        if (back) {
            if (view.boundsMovement !== Flickable.StopAtBounds)
                last -= over;
            fling.comeBack(over);
            restart();
            // A list jumps to its end once it has heard the finger leave.
            Qt.callLater(root.hold, over);
            return;
        }
        const speed = Touch.speed();
        gone = 0;
        // The content goes the other way than what is seen of it.
        if (fling.start(-(across ? speed.x : speed.y)))
            restart();
    }

    onTriggered: {
        if (follows) {
            // What is before it changed its length.
            pulledFrom += here() - last;
            pull(travel() - gone);
            return;
        }
        // The view only rounds it.
        if (!back && Math.abs(here() - last) >= 1) {
            yieldView();
            return;
        }
        const way = fling.next();
        if (back) {
            // `Stretch` shows it, and the content stays at the end.
            place(last + way);
        } else {
            const now = wholePixels(way);
            place(here() + now - gone);
            gone = now;
            last = here();
            if (pulled() !== 0) {
                if (view.boundsMovement !== Flickable.StopAtBounds) {
                    halt();
                    return;
                }
                back = true;
                fling.hit();
            }
        }
        if (fling.isOver())
            halt();
    }

    readonly property Connections ofView: Connections {
        target: root.view

        function onDragStarted(): void {
            Sliding.pressed = false;
            if (Touch.isFinger())
                root.follow();
        }

        function onDraggingHorizontallyChanged(): void {
            if (!root.view.draggingHorizontally)
                root.start(true);
        }

        function onDraggingVerticallyChanged(): void {
            if (!root.view.draggingVertically)
                root.start(false);
        }

        function onFlickStarted(): void {
            if (!root.replaces)
                return;
            root.replaces = false;
            root.view.cancelFlick();
            if (root.pulled() !== 0)
                root.view.returnToBounds();
        }
    }

    readonly property Connections ofTouch: Connections {
        target: Touch

        // The view then takes the finger at once, and nothing in it is tapped, as
        // when it goes on by itself.
        function onPressed(x: real, y: real): void {
            root.replaces = false;
            root.caught = false;
            root.lost = false;
            root.lift.stop();
            if (!root.running || !root.view.contains(root.view.mapFromItem(null, x, y)))
                return;
            root.halt();
            if (root.back)
                return;
            const speed = -Math.sign(root.gone) * 1000;
            root.view.flick(root.across ? speed : 0, root.across ? 0 : speed);
            root.caught = root.view.flicking;
            Qt.callLater(root.calm);
        }

        function onLost(): void {
            root.letGo();
        }

        // The view follows the focus again.
        function onUsedChanged(): void {
            if (!Touch.used)
                root.yieldView();
        }
    }
}
