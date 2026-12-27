#include "bathynomos-kit-ui/stage.h"

#include "bathynomos-kit-ui/src/touch.cxxqt.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QEvent>
#include <QtCore/QJniEnvironment>
#include <QtCore/QJniObject>
#include <QtCore/QObject>
#include <QtQuick/QQuickWindow>

#include <atomic>

namespace bathynomos::kit {

namespace {

constexpr auto Stage = "io/github/bathynomos/kit/Stage";

bool isHandheld() {
  static const bool answer = QJniObject::callStaticMethod<jboolean>(
      Stage, "isHandheld", "(Landroid/content/Context;)Z",
      QNativeInterface::QAndroidApplication::context().object());
  return answer;
}

// Qt closes the window as the application ends, which deletes its
// `QAndroidPlatformWindow`. That object may be in the middle of
// `applicationStateChanged`, whose `flushWindowSystemEvents` delivers the end,
// and which goes on with it afterwards. Without the close, it lives as long as
// the window. The event stays accepted, so that the application still ends.
class Keeper : public QObject {
public:
  using QObject::QObject;

  bool eventFilter(QObject *, QEvent *event) override {
    return event->type() == QEvent::Close;
  }
};

// How many pictures the window has shown.
std::atomic<jint> pictures = 0;

jint countPictures(JNIEnv *, jclass) { return pictures; }

// Before the window asks for a surface: see `Surfaces.java`.
void tellPictures(QQuickWindow &window) {
  QObject::connect(
      &window, &QQuickWindow::frameSwapped, &window, [] { ++pictures; },
      Qt::DirectConnection);
  QJniEnvironment().registerNativeMethods(
      "io/github/bathynomos/kit/Surfaces",
      {{"countPictures", "()I", reinterpret_cast<void *>(countPictures)}});
}

} // namespace

void takeStage(QQuickWindow &window, Scene scene) {
  const bool isFirst = !window.isVisible();
  if (isFirst) {
    window.installEventFilter(new Keeper(&window));
    tellPictures(window);
  }
  if (!isHandheld()) {
    window.showFullScreen();
    return;
  }
  if (isFirst) {
    // No button has been pressed yet.
    setTouched(true);
    // Under the bars too.
    window.setFlag(Qt::MaximizeUsingFullscreenGeometryHint);
  }
  if (scene == Scene::Pages) {
    window.showMaximized();
  } else {
    window.showFullScreen();
  }
  QNativeInterface::QAndroidApplication::runOnAndroidMainThread([scene] {
    QJniObject::callStaticMethod<void>(
        Stage, "turn", "(Landroid/app/Activity;I)V",
        QNativeInterface::QAndroidApplication::context().object(),
        static_cast<jint>(scene));
  });
}

} // namespace bathynomos::kit
