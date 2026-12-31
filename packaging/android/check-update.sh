#!/usr/bin/env bash
# Checks that an application opens on a phone, installed over an earlier version
# that was opened, as its updates are.
# Usage: check-update.sh <application> <directory for the pictures of the screen> <file> [earlier file]
set -euo pipefail

application=$1
pictures=$2
file=$3
earlier=${4-}
launcher=LAUNCHER
source "$(dirname "$0")/emulator.sh"

# start <file>
start() {
  adb install -r "$1"
  activity=$(adb shell cmd package resolve-activity --brief -c "android.intent.category.$launcher" "$application" | tail -n 1)
  activity=${activity#*/}
  open
}

if [ -n "$earlier" ]; then
  start "$earlier"
  sleep 20
  picture earlier
  # What the earlier version does wrong, this one may repair.
  adb logcat -b crash -c
fi
start "$file"
runs 20 || fail 'it does not open'
picture updated
is_sound
