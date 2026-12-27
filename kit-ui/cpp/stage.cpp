#include "bathynomos-kit-ui/stage.h"

#include <QtQuick/QQuickWindow>

namespace bathynomos::kit {

void takeStage(QQuickWindow &window, Scene) { window.showFullScreen(); }

} // namespace bathynomos::kit
