#pragma once

#include <cstdint>

#include "rust/cxx.h"

namespace bathynomos::kit {

// The languages of the system, the one it prefers first.
::rust::Vec<::rust::String> languages();

// The language of a locale and the script it is written in, told or not: that
// of "zh-HK" is "zh-Hant".
::rust::String writtenLanguage(::rust::Str locale);

// Gives the application a translation. The data must outlive it.
void installTranslation(::rust::Slice<const std::uint8_t> translation);

// Adds a typeface to those of the system. The data must outlive the
// application.
void installTypeface(::rust::Slice<const std::uint8_t> typeface);

} // namespace bathynomos::kit
