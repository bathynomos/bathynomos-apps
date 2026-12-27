#include "hearth-kit-ui/stage.h"

#include <QtQuick/QQuickWindow>

namespace hearth::kit {

void takeStage(QQuickWindow &window, Scene) { window.showFullScreen(); }

} // namespace hearth::kit
