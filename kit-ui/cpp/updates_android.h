#pragma once

#include "rust/cxx.h"

namespace bathynomos::kit {

// The methods of `Updates.java`, from any thread.
bool mayInstall();
void allowInstalling();
void install(rust::Str file);

} // namespace bathynomos::kit
