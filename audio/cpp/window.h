#pragma once

#include <QtQuick/QQuickView>

#include <memory>

#include "bathynomos-kit-ui/awake.h"

namespace bathynomos::audio {

class Audio;
struct AudioSetup;

// The only window, over the whole screen.
class Window : public QQuickView
{
    Q_OBJECT

public:
    // The music must outlive the window.
    explicit Window(Audio &audio);

    // What loads the view.
    QQmlEngine &viewEngine() { return *engine(); }
    // False when the view cannot be loaded.
    bool open();

private:
    void stayAwake();
    // Leaves the screen to what was there before.
    void makeWay();

    Audio &m_audio;
    kit::Awake m_awake { QStringLiteral("Audio") };
};

// Gives the numbers a decimal point again: Qt takes the locale of the
// environment, and libmpv refuses a comma. Must come after the application, and
// before the player.
void writeNumbersPlainly();

std::unique_ptr<Audio> newAudio(AudioSetup setup);
std::unique_ptr<Window> newWindow(Audio &audio);

} // namespace bathynomos::audio
