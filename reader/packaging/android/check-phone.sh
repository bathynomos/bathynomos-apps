#!/usr/bin/env bash
# Opens the trial of the multimedia pages on a phone, goes through them with a finger
# and turns the phone.
# Usage: check-phone.sh <file> <directory for the pictures of the screen>
set -euo pipefail

application=io.github.bathynomos.trial
activity=io.github.bathynomos.kit.BathynomosActivity
launcher=LAUNCHER
pictures=$2
here=$(dirname "$0")
source "$here/../../../packaging/android/emulator.sh"

adb install -r "$1"
open
runs 20 || fail 'it does not open'
picture home
hold 1
sleep 3
picture home-lying-down
sleep 5
picture home-lying-down-later
hold 0
sleep 3
adb shell input swipe 900 600 300 600 200
sleep 2
picture home-moved
adb shell input tap 216 1700
sleep 3
picture films
for _ in 1 2 3; do
  adb shell input swipe 540 1800 540 600 150
  sleep 2
done
picture films-moved
hold 1
sleep 3
picture films-lying-down
hold 0
sleep 3
picture films-upright-again
hold 1
sleep 1
picture films-just-turned
hold 0
sleep 2
adb shell input keyevent KEYCODE_BACK
sleep 2
picture home-again
runs 2 || fail 'it does not stay open'
is_sound
