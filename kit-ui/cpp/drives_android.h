#pragma once

#include "rust/cxx.h"

namespace bathynomos::kit {

// The methods of `Drives.java`, from any thread.
rust::Vec<rust::String> drives();
bool canReadDrives();
bool canAskForDrives();
void askForDrives();

} // namespace bathynomos::kit
