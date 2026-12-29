#include "bathynomos-kit-ui/updates_android.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QJniObject>

namespace bathynomos::kit {

namespace {

constexpr auto Browser = "io/github/bathynomos/kit/Browser";

} // namespace

bool hasBrowser() {
  return QJniObject::callStaticMethod<jboolean>(
      Browser, "isThere", "(Landroid/content/Context;)Z",
      QNativeInterface::QAndroidApplication::context().object());
}

bool browse(rust::Str address) {
  const QJniObject text = QJniObject::fromString(QString::fromUtf8(
      address.data(), static_cast<qsizetype>(address.size())));
  return QJniObject::callStaticMethod<jboolean>(
      Browser, "open", "(Landroid/content/Context;Ljava/lang/String;)Z",
      QNativeInterface::QAndroidApplication::context().object(),
      text.object<jstring>());
}

} // namespace bathynomos::kit
