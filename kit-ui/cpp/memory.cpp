#include "bathynomos-kit-ui/memory.h"

#include <QtCore/QByteArrayView>
#include <QtCore/QtEnvironmentVariables>

namespace bathynomos::kit {

void freeMemoryAtOnce() { qputenv("QV4_GC_TIMELIMIT", "0"); }

} // namespace bathynomos::kit
