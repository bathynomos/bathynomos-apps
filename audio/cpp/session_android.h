#pragma once

#include "rust/cxx.h"

#include <cstdint>

// What Android shows of the music: see `AudioService.java`.
namespace bathynomos::audio {

// The length and the position are in seconds.
void showSong(std::uint64_t number, rust::Str title, rust::Str artist, rust::Str album, double length, double position,
              double speed, bool isPlaying, bool canSkip);
// The file of the cover of that song.
void showCover(std::uint64_t number, rust::Slice<const std::uint8_t> file);
void showNothing();

} // namespace bathynomos::audio
