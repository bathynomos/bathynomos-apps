#include "bathynomos-audio/window.h"

#include "bathynomos-kit-ui/memory.h"
#include "bathynomos-kit-ui/stage.h"
#include "bathynomos-kit-ui/touch.h"
#include "bathynomos-audio/src/bridge/audio.cxxqt.h"
#include "bathynomos-audio/src/bridge/window.cxx.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QLoggingCategory>
#include <QtGui/QCursor>
#include <QtGui/QScreen>
#include <QtQml/QQmlEngine>
#include <QtQml/QQmlError>
#include <QtQuick/QQuickItem>

#ifdef Q_OS_ANDROID
#include <QtCore/QJniObject>
#endif

#include <clocale>
#include <utility>

namespace bathynomos::audio {

namespace {

Q_LOGGING_CATEGORY(lcWindow, "bathynomos.audio.window")

} // namespace

Window::Window(Audio &audio)
    : m_audio(audio)
{
    setColor(Qt::black);
    setCursor(Qt::BlankCursor);
    setResizeMode(QQuickView::SizeRootObjectToView);
    kit::watchTouch(*this);
}

bool Window::open()
{
    setInitialProperties({ { QStringLiteral("audio"), QVariant::fromValue(&m_audio) } });
    setGeometry(screen()->geometry());
    loadFromModule("BathynomOS.Audio", "Main");
    if (!rootObject()) {
        for (const QQmlError &error : errors()) {
            qCCritical(lcWindow) << error;
        }
        return false;
    }
    connect(&m_audio, &Audio::changed, this, &Window::stayAwake);
    connect(&m_audio, &Audio::left, qApp, &QCoreApplication::quit);
    connect(&m_audio, &Audio::hidden, this, &Window::makeWay);
    kit::takeStage(*this, kit::Scene::Pages);
    return true;
}

void Window::stayAwake()
{
#ifdef Q_OS_ANDROID
    // The music goes on without the screen, which only stays on for the words.
    const bool isUseful = m_audio.playing() && m_audio.onPlayer() && m_audio.face() == Playing::Face::Words;
#else
    const bool isUseful = m_audio.playing();
#endif
    m_awake.keep(isUseful, QStringLiteral("Audio"));
}

void Window::makeWay()
{
#ifdef Q_OS_ANDROID
    QNativeInterface::QAndroidApplication::runOnAndroidMainThread([] {
        const QJniObject activity = QNativeInterface::QAndroidApplication::context();
        activity.callMethod<jboolean>("moveTaskToBack", true);
    });
#endif
}

void writeNumbersPlainly()
{
    std::setlocale(LC_NUMERIC, "C");
}

std::unique_ptr<Audio> newAudio(AudioSetup setup)
{
    return std::make_unique<Audio>(std::move(setup));
}

std::unique_ptr<Window> newWindow(Audio &audio)
{
    kit::freeMemoryAtOnce();
    return std::make_unique<Window>(audio);
}

} // namespace bathynomos::audio
