// Preloaded in an application of Qt Quick: presses the keys that stand for the
// buttons of a controller, touches the screen, and reads what is written on the screen, as the walk
// that DRIVE names says.
#include <QtCore/QtCore>
#include <QtGui/QtGui>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>
#include <QtTest/qtesttouch.h>

#include <chrono>
#include <cstdio>
#include <thread>

namespace {

QQuickWindow *window()
{
    return qobject_cast<QQuickWindow *>(QGuiApplication::allWindows().value(0));
}

// Runs on the thread of the interface, and waits for it.
template<class F>
void there(F f)
{
    QMetaObject::invokeMethod(qApp, f, Qt::BlockingQueuedConnection);
}

void nap(int ms)
{
    std::this_thread::sleep_for(std::chrono::milliseconds(ms));
}

void read(const QQuickItem *item, qreal opacity, QStringList &into)
{
    opacity *= item->opacity();
    if (!item->isVisible() || opacity < 0.05)
        return;
    if (item->inherits("QQuickText")) {
        const QString text = item->property("text").toString();
        const QRectF at = item->mapRectToScene(item->boundingRect());
        if (!text.isEmpty() && QRectF({}, item->window()->size()).intersects(at))
            into << text;
    }
    for (const QQuickItem *child : item->childItems())
        read(child, opacity, into);
}

// Where this text is; nothing when it is not on the screen.
QRectF place(const QQuickItem *item, qreal opacity, const QString &text)
{
    opacity *= item->opacity();
    if (!item->isVisible() || opacity < 0.05)
        return {};
    if (item->inherits("QQuickText") && item->property("text").toString() == text)
        return item->mapRectToScene(item->boundingRect()) & QRectF({}, item->window()->size());
    for (const QQuickItem *child : item->childItems()) {
        if (const QRectF at = place(child, opacity, text); !at.isEmpty())
            return at;
    }
    return {};
}

// The first thing that scrolls with a page and is drawn there, inside `seen`.
const QQuickItem *scrolled(const QQuickItem *item, const QRectF &there, QRectF seen, bool scrolls)
{
    if (!item->isVisible() || item->opacity() < 0.05)
        return nullptr;
    const QRectF at = item->mapRectToScene(item->boundingRect()) & seen;
    if (scrolls && (item->flags() & QQuickItem::ItemHasContents) && at.intersects(there))
        return item;
    if (item->clip())
        seen = at;
    const bool moves = scrolls || item->inherits("QQuickFlickable");
    for (const QQuickItem *child : item->childItems()) {
        if (const QQuickItem *found = scrolled(child, there, seen, moves))
            return found;
    }
    return nullptr;
}

// Whether this text is on the screen, and nothing that scrolls goes over it.
bool isClear(const QString &text)
{
    bool clear = false;
    there([&] {
        const QQuickItem *all = window()->contentItem();
        const QRectF at = place(all, 1, text);
        clear = !at.isEmpty() && !scrolled(all, at, QRectF({}, window()->size()), false);
    });
    return clear;
}

QStringList texts()
{
    QStringList found;
    there([&] { read(window()->contentItem(), 1, found); });
    return found;
}

void press(int key)
{
    for (const auto type : { QEvent::KeyPress, QEvent::KeyRelease }) {
        there([&] { QCoreApplication::postEvent(window(), new QKeyEvent(type, key, Qt::NoModifier)); });
        nap(40);
    }
    // What the key opens comes in its place.
    nap(500);
}

// The keys of a keyboard.
void type(const QString &text)
{
    for (const QChar letter : text) {
        for (const auto type : { QEvent::KeyPress, QEvent::KeyRelease }) {
            const int key = letter.toUpper().unicode();
            there([&] { QCoreApplication::postEvent(window(), new QKeyEvent(type, key, Qt::NoModifier, letter)); });
        }
        nap(20);
    }
}

// A finger touches this text, and goes that far up or down before it leaves. Tells
// whether the text is on the screen.
bool touch(const QString &text, int way)
{
    static QPointingDevice *const screen = QTest::createTouchDevice();
    QRectF at;
    there([&] { at = place(window()->contentItem(), 1, text); });
    if (at.isEmpty())
        return false;
    const QPoint point = at.center().toPoint();
    there([&] { QTest::touchEvent(window(), screen).press(0, point); });
    nap(40);
    constexpr int steps = 20;
    for (int step = 1; way != 0 && step <= steps; ++step) {
        there([&] { QTest::touchEvent(window(), screen).move(0, point + QPoint(0, way * step / steps)); });
        nap(16);
    }
    // One that stays does not throw the page.
    nap(way != 0 ? 200 : 0);
    there([&] { QTest::touchEvent(window(), screen).release(0, point + QPoint(0, way)); });
    nap(500);
    return true;
}

void walk()
{
    while (!QCoreApplication::instance())
        nap(50);
    for (bool open = false; !open; nap(50))
        there([&] { open = window() != nullptr && window()->isExposed(); });
    QFile file(qEnvironmentVariable("DRIVE"));
    if (!file.open(QIODevice::ReadOnly))
        return;
    const QMap<QString, int> buttons {
        { "up", Qt::Key_Up },       { "down", Qt::Key_Down },  { "left", Qt::Key_Left },
        { "right", Qt::Key_Right }, { "a", Qt::Key_Return },   { "b", Qt::Key_Escape },
        { "y", Qt::Key_Space },     { "menu", Qt::Key_Tab },
    };
    const QStringList lines = QString::fromUtf8(file.readAll()).split('\n');
    for (int number = 1; number <= lines.size(); ++number) {
        const QString line = lines[number - 1].trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        std::fprintf(stderr, "walk: line %d\n", number);
        const QString verb = line.section(' ', 0, 0);
        const QString rest = line.section(' ', 1);
        if (buttons.contains(verb)) {
            for (int i = 0; i < qMax(1, rest.toInt()); ++i)
                press(buttons[verb]);
            continue;
        }
        if (verb == "size") {
            const QSize size(rest.section('x', 0, 0).toInt(), rest.section('x', 1).toInt());
            there([&] {
                window()->showNormal();
                window()->resize(size);
            });
            nap(500);
            continue;
        }
        if (verb == "type") {
            type(QString(rest).replace("$FEED", qEnvironmentVariable("FEED")));
            continue;
        }
        if (verb == "tap" && touch(rest, 0))
            continue;
        if (verb == "drag" && touch(rest.section(' ', 1), rest.section(' ', 0, 0).toInt()))
            continue;
        const bool isKnown = verb == "see" || verb == "gone" || verb == "clear";
        // Longer than the ten seconds that Audio lets pass before it keeps a place again.
        bool found = false;
        for (int tries = 0; isKnown && tries < 150 && !found; ++tries, nap(100))
            found = verb == "clear" ? isClear(rest) : texts().contains(rest) == (verb == "see");
        if (!found) {
            std::fprintf(stderr, "walk: failed at \"%s\", with on the screen: %s\n", qPrintable(line),
                         qPrintable(texts().join(" | ")));
            there([] { QCoreApplication::exit(1); });
            return;
        }
    }
}

} // namespace

__attribute__((constructor)) static void start()
{
    if (qEnvironmentVariableIsSet("DRIVE"))
        std::thread(walk).detach();
}
