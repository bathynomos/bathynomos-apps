#!/usr/bin/env bash
# Checks that files of an application open on a phone, each installed over the one
# before, as its updates are.
# Usage: check-update.sh <application> <directory for the pictures of the screen> <file>...
set -euo pipefail

application=$1
pictures=$2
shift 2
launcher=LAUNCHER
source "$(dirname "$0")/emulator.sh"

for file in "$@"; do
  adb install -r "$file"
  version=$(adb shell dumpsys package "$application" | sed --quiet 's/^ *versionName=//p' | head -n 1)
  activity=$(adb shell cmd package resolve-activity --brief -c "android.intent.category.$launcher" "$application" | tail -n 1)
  activity=${activity#*/}
  open
  runs 20 || fail "$version does not open"
  picture "$version"
  is_sound
done
