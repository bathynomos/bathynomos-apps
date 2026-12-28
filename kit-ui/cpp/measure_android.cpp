#include "bathynomos-kit-ui/measure_android.h"

#include "bathynomos-kit-ui/src/measure.cxx.h"

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <QtCore/QByteArray>
#include <QtCore/QCoreApplication>
#include <QtCore/QJniEnvironment>
#include <QtCore/QJniObject>
#include <QtGui/QGuiApplication>
#include <QtQuick/QQuickWindow>

#include <atomic>
#include <deque>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace bathynomos::kit {

namespace {

constexpr auto Measure = "io/github/bathynomos/kit/Measure";

void note(const QByteArray &line) {
  takeNote(rust::Str(line.constData(), static_cast<std::size_t>(line.size())));
}

// When Android showed the pictures, which it tells some pictures later. On the
// thread that draws them.
class Shown {
public:
  void draw() {
    const EGLDisplay display = eglGetCurrentDisplay();
    const EGLSurface surface = eglGetCurrentSurface(EGL_DRAW);
    if (surface != drawn || recording != recordings) {
      drawn = surface;
      recording = recordings;
      waiting.clear();
      prepare(display, surface);
    }
    EGLuint64KHR frame = 0;
    if (!names.empty() && nextFrame(display, surface, &frame) == EGL_TRUE)
      waiting.push_back(
          {frame, Times(names.size(), EGL_TIMESTAMP_PENDING_ANDROID)});
  }

  void look() {
    const auto count = static_cast<EGLint>(names.size());
    for (Picture &picture : waiting) {
      Times times = picture.times;
      picture.isKept =
          timestamps(eglGetCurrentDisplay(), eglGetCurrentSurface(EGL_DRAW),
                     picture.frame, count, names.data(),
                     times.data()) == EGL_TRUE;
      if (picture.isKept)
        picture.times = times;
    }
    // Android forgets a picture after some others, whether it was shown or not.
    while (!waiting.empty() &&
           (!waiting.front().isKept || waiting.front().isShown())) {
      tell(waiting.front());
      waiting.pop_front();
    }
  }

  // Of a new recording, from any thread.
  static void renew() { ++recordings; }

private:
  using Times = std::vector<EGLnsecsANDROID>;

  struct Picture {
    EGLuint64KHR frame;
    Times times;
    bool isKept = true;

    bool isShown() const {
      return times.back() != EGL_TIMESTAMP_PENDING_ANDROID;
    }
  };

  void prepare(EGLDisplay display, EGLSurface surface) {
    names.clear();
    QByteArray line = "tells";
    if (nextFrame != nullptr && isTold != nullptr && timestamps != nullptr &&
        eglSurfaceAttrib(display, surface, EGL_TIMESTAMPS_ANDROID, EGL_TRUE) ==
            EGL_TRUE) {
      for (const auto &[name, word] :
           {std::pair(EGL_RENDERING_COMPLETE_TIME_ANDROID, " drawn"),
            std::pair(EGL_COMPOSITION_LATCH_TIME_ANDROID, " taken"),
            std::pair(EGL_DISPLAY_PRESENT_TIME_ANDROID, " shown")}) {
        if (isTold(display, surface, name) == EGL_TRUE) {
          names.push_back(name);
          line += word;
        }
      }
    }
    note(line);
  }

  static void tell(const Picture &picture) {
    QByteArray line = "shown " + QByteArray::number(picture.frame);
    for (const EGLnsecsANDROID time : picture.times)
      line += time < 0 ? QByteArrayLiteral(" -")
                       : ' ' + QByteArray::number(
                                   static_cast<double>(time) / 1e6, 'f', 2);
    note(line);
  }

  static inline std::atomic<int> recordings = 0;

  PFNEGLGETNEXTFRAMEIDANDROIDPROC nextFrame =
      reinterpret_cast<PFNEGLGETNEXTFRAMEIDANDROIDPROC>(
          eglGetProcAddress("eglGetNextFrameIdANDROID"));
  PFNEGLGETFRAMETIMESTAMPSUPPORTEDANDROIDPROC isTold =
      reinterpret_cast<PFNEGLGETFRAMETIMESTAMPSUPPORTEDANDROIDPROC>(
          eglGetProcAddress("eglGetFrameTimestampSupportedANDROID"));
  PFNEGLGETFRAMETIMESTAMPSANDROIDPROC timestamps =
      reinterpret_cast<PFNEGLGETFRAMETIMESTAMPSANDROIDPROC>(
          eglGetProcAddress("eglGetFrameTimestampsANDROID"));
  std::vector<EGLint> names;
  EGLSurface drawn = EGL_NO_SURFACE;
  int recording = 0;
  std::deque<Picture> waiting;
};

void watch(QQuickWindow &window) {
  const auto shown = std::make_shared<Shown>();
  const auto listen = [&window](auto signal, auto hear) {
    QObject::connect(
        &window, signal, &window,
        [hear] {
          if (takesNotes())
            hear();
        },
        Qt::DirectConnection);
  };
  listen(&QQuickWindow::beforeSynchronizing, [] { note("sync"); });
  listen(&QQuickWindow::beforeRendering, [] { note("draw"); });
  listen(&QQuickWindow::afterRendering, [shown] {
    note("drawn");
    shown->draw();
  });
  listen(&QQuickWindow::frameSwapped, [shown] {
    note("swap");
    shown->look();
  });
}

void open(JNIEnv *, jclass) {
  Shown::renew();
  openNotes();
}

void take(JNIEnv *, jclass, jstring line) {
  note(QJniObject(line).toString().toUtf8());
}

jstring close(JNIEnv *environment, jclass) {
  return environment->NewStringUTF(std::string(closeNotes()).c_str());
}

} // namespace

void measure() {
  auto *window = qobject_cast<QQuickWindow *>(QGuiApplication::focusWindow());
  if (window == nullptr)
    return;
  static const bool isReady = [window] {
    watch(*window);
    return QJniEnvironment().registerNativeMethods(
        Measure,
        {{"open", "()V", reinterpret_cast<void *>(open)},
         {"note", "(Ljava/lang/String;)V", reinterpret_cast<void *>(take)},
         {"close", "()Ljava/lang/String;", reinterpret_cast<void *>(close)}});
  }();
  if (!isReady)
    return;
  QNativeInterface::QAndroidApplication::runOnAndroidMainThread([] {
    QJniObject::callStaticMethod<void>(
        Measure, "start", "(Landroid/app/Activity;)V",
        QNativeInterface::QAndroidApplication::context().object());
  });
}

} // namespace bathynomos::kit
