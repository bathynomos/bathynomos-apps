#include "bathynomos-kit-ui/transfers_android.h"

#include <QtCore/QCoreApplication>
#include <QtCore/QJniObject>

namespace bathynomos::kit {

void keepTransferring(bool allowsMetered) {
  QNativeInterface::QAndroidApplication::runOnAndroidMainThread([allowsMetered] {
    QJniObject::callStaticMethod<void>(
        "io/github/bathynomos/kit/Transfers", "keep",
        "(Landroid/app/Activity;Z)V",
        QNativeInterface::QAndroidApplication::context().object(),
        static_cast<jboolean>(allowsMetered));
  });
}

} // namespace bathynomos::kit
