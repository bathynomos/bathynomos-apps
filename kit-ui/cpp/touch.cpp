#include "bathynomos-kit-ui/touch.h"

#include "bathynomos-kit-ui/src/touch.cxxqt.h"

#include <QtCore/QEvent>
#include <QtCore/QObject>
#include <QtCore/QPointer>
#include <QtGui/QEventPoint>
#include <QtGui/QGuiApplication>
#include <QtGui/QPointerEvent>
#include <QtGui/QScreen>
#include <QtGui/QStyleHints>
#include <QtQuick/QQuickItem>

namespace bathynomos::kit {

namespace {

// The singleton of the view, once it has asked for it.
QPointer<Touch> view;

// What moves with the finger, which the window does not hear.
QPointer<QQuickItem> taker;

#ifndef Q_OS_ANDROID
// There, `BathynomosActivity` tells it, with the right times.
void trace(const QPointerEvent &event, Step step)
{
    if (event.pointCount() > 1)
        step = Step::Lose;
    const QPointF place = event.points().constFirst().scenePosition();
    traceFinger(step, static_cast<double>(event.timestamp()), place.x(), place.y());
}
#endif

void press(const QPointerEvent &event, bool isFinger)
{
    taker.clear();
    tellPress(isFinger);
    if (view != nullptr) {
        const QPointF place = event.points().constFirst().scenePosition();
        Q_EMIT view->pressed(place.x(), place.y());
    }
}

void release()
{
    taker.clear();
    if (view != nullptr)
        Q_EMIT view->released();
}

class Watcher : public QObject
{
public:
    using QObject::QObject;

    bool eventFilter(QObject *watched, QEvent *event) override
    {
        switch (event->type()) {
        case QEvent::TouchBegin:
        case QEvent::TabletPress: {
            const auto &finger = static_cast<QPointerEvent &>(*event);
#ifndef Q_OS_ANDROID
            trace(finger, Step::Press);
#endif
            setTouched(true);
            press(finger, true);
            break;
        }
        case QEvent::TouchUpdate:
        case QEvent::TabletMove: {
            auto &finger = static_cast<QPointerEvent &>(*event);
#ifndef Q_OS_ANDROID
            trace(finger, Step::Go);
#endif
            const QEventPoint &point = finger.points().constFirst();
            if (taker != nullptr) {
                if (finger.pointCount() == 1) {
                    // A view would take it from what is under it at this move.
                    if (finger.exclusiveGrabber(point) != taker)
                        finger.setExclusiveGrabber(point, taker);
                    event->accept();
                    return true;
                }
                taker.clear();
                if (view != nullptr)
                    Q_EMIT view->lost();
            }
            break;
        }
        case QEvent::TouchEnd:
        case QEvent::TabletRelease:
#ifndef Q_OS_ANDROID
            trace(static_cast<QPointerEvent &>(*event), Step::Release);
#endif
            release();
            break;
        case QEvent::TouchCancel:
#ifndef Q_OS_ANDROID
            // It tells no place.
            traceFinger(Step::Lose, 0, 0, 0);
#endif
            release();
            break;
        case QEvent::MouseButtonPress:
        case QEvent::Wheel:
            // The finger that drags a view keeps it.
            if (taker == nullptr)
                press(static_cast<QPointerEvent &>(*event), false);
            break;
#ifndef Q_OS_ANDROID
        // There, `BathynomosActivity` tells the buttons, and these are what the
        // keyboard of the system types.
        case QEvent::KeyPress:
            setTouched(false);
            break;
#endif
        default:
            break;
        }
        return QObject::eventFilter(watched, event);
    }
};

} // namespace

void watchTouch(QObject &window)
{
    // That of Android, a little less than that of Qt.
    constexpr int leastDrag = 8;
    QGuiApplication::styleHints()->setStartDragDistance(leastDrag);
    window.installEventFilter(new Watcher(&window));
}

void tellPresses(Touch &touch)
{
    view = &touch;
}

void takeFinger(QQuickItem *view)
{
    taker = view;
}

void letGo()
{
    taker.clear();
}

bool isTaken()
{
    return taker != nullptr;
}

double refreshRate()
{
    const QScreen *screen = QGuiApplication::primaryScreen();
    return screen == nullptr ? 0 : screen->refreshRate();
}

} // namespace bathynomos::kit
