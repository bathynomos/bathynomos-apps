#pragma once

#include "rust/cxx.h"

namespace bathynomos::kit {

// The methods of `Browser.java`, from any thread.
bool hasBrowser();
bool browse(rust::Str address);

} // namespace bathynomos::kit
