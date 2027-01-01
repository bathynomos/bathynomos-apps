#!/usr/bin/env bash
# Fetches what builds for Android from Linux: its SDK with the NDK, whose licence
# (https://developer.android.com/studio/terms) this accepts, and Qt.
# Usage: toolchain.sh <directory to make> <arm64-v8a, armeabi-v7a or x86_64>...
set -euo pipefail

directory=$(realpath --canonicalize-missing "$1")
shift
work=$(mktemp --directory)
trap 'rm --recursive "$work"' EXIT

# fetch <address> <sha256>
fetch() {
  curl --fail --silent --show-error --location --retry 3 --output "$work/archive" "$1"
  echo "$2  $work/archive" | sha256sum --check --quiet
}

fetch https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip \
  2d2d50857e4eb553af5a6dc3ad507a17adf43d115264b1afc116f95c92e5e258
unzip -q "$work/archive" -d "$work"
manager=("$work/cmdline-tools/bin/sdkmanager" "--sdk_root=$directory/sdk")
# It closes the pipe once all is accepted.
(yes || true) | "${manager[@]}" --licenses > "$work/log"
"${manager[@]}" "platforms;android-37.0" "build-tools;36.0.0" "platform-tools" \
  "ndk;30.0.16248370" > "$work/log"

qt=https://download.qt.io/online/qtsdkrepository/all_os/android/qt6_6121
for abi in "$@"; do
  # The system that built it is in the name, and does not matter.
  case $abi in
    arm64-v8a)
      name=arm64_v8a built=MacOS-MacOS_15-Clang-Android-Android_ANY-ARM64
      base=143bc567c75539ac2e0bbe1030eb30ae124ee49ca5f4e61708d21f8fce47c0c6
      declarative=eb02abcb7819a99c14eb2126b64a9ae13ecef8950dd43f659841f81cae41e94b
      ;;
    x86_64)
      name=x86_64 built=Linux-RHEL_9_6-Clang-Android-Android_ANY-X86_64
      base=0df4dca9c41ecb720cac5822baa26d008acaf838ccc4e63ecb3221efbcc71740
      declarative=4c1a521bd1a43c432af41ef1731810e20538b67b9e05f77980db63f49605a2af
      ;;
  esac
  archives="$qt/qt6_6121_$name/qt.qt6.6121.android_$name/6.12.1-0-202611180426"
  fetch "${archives}qtbase-$built.7z" "$base"
  7z x -y -bd -bso0 "-o$directory/qt/$abi" "$work/archive"
  fetch "${archives}qtdeclarative-$built.7z" "$declarative"
  7z x -y -bd -bso0 "-o$directory/qt/$abi" "$work/archive"
done
