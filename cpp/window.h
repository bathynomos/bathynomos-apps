#pragma once

#include <QtQuick/QQuickView>

#include <memory>

#include "bathynomos-kit-ui/awake.h"
#include "bathynomos-kit-ui/stage.h"
#include "rust/cxx.h"

struct mpv_handle;

namespace bathynomos::cinema {

class Browser;
class Linker;
class Player;
struct Thumbnails;

// The only window, over the whole screen.
class Window : public QQuickView
{
    Q_OBJECT

public:
    Window(Player &player, mpv_handle *film, ::rust::Box<Thumbnails> thumbnails);

    // Shows titles too, and links a server; without, the application ends with
    // the film. To call before `open`.
    void browse(Browser &browser, Linker &linker);
    // What loads the view.
    QQmlEngine &viewEngine() { return *engine(); }
    // False when the view cannot be loaded.
    bool open();

private:
    Player &m_player;
    Browser *m_browser = nullptr;
    Linker *m_linker = nullptr;
    mpv_handle *m_film;
    // A film is on the screen, and not the titles.
    kit::Scene m_scene = kit::Scene::Film;
    // The application was in the background.
    bool m_suspended = false;
    kit::Awake m_awake { QStringLiteral("Cinema") };
};

std::unique_ptr<Window> newWindow(Player &player, mpv_handle *film,
                                  ::rust::Box<Thumbnails> thumbnails);

// To call once Qt has started, before the first window.
void prepareQt();

} // namespace bathynomos::cinema
