#!/usr/bin/env bash
# Builds the signed TV app into dist/music-tv.apk, and its build id into
# dist/music-tv.build (served at /tv/version, so installed TVs update).
#
#   scripts/build-tv-apk.sh            64- and 32-bit ARM in one APK
#   scripts/build-tv-apk.sh arm64      64-bit ARM only (fast: Skia comes prebuilt)
#   scripts/build-tv-apk.sh armv7      32-bit ARM only (what the TV at home runs)
#
# 32-bit ARM builds Skia from source the first time (about half an hour),
# because rust-skia publishes no prebuilt 32-bit Android binaries.
#
# Needs rustup's Android targets, the Android SDK with build-tools 35 and
# NDK 27, a JDK, and cargo-apk. See README "TV app".
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# rustup installs here, and only login shells add it to PATH.
if ! command -v cargo >/dev/null && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/27.2.12479018}"
# Building Skia from source (32-bit ARM) reads this name.
export ANDROID_NDK="$ANDROID_NDK_ROOT"
# cargo-apk looks for the build scripts' output under target/, so a
# build-dir set elsewhere (this box's ~/.cargo/config.toml) breaks it
# with "No such file or directory" once the Rust build has finished.
export CARGO_BUILD_BUILD_DIR="$root/target"

# Updates only install over an APK signed with the same key, so keep it.
keystore="${MUSIC_TV_KEYSTORE:-$HOME/.config/music/tv-release.keystore}"
password="${MUSIC_TV_KEYSTORE_PASSWORD:-music-tv}"
if [[ ! -f "$keystore" ]]; then
  mkdir -p "$(dirname "$keystore")"
  keytool -genkeypair -keystore "$keystore" -storepass "$password" -keypass "$password" \
    -alias music-tv -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Music TV" >/dev/null
  echo "Created signing key $keystore. Back it up: updates need the same key."
fi
export CARGO_APK_RELEASE_KEYSTORE="$keystore"
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD="$password"

# The app compares this with the server's /tv/version to update itself.
# The APK's versionCode stays the same: Android installs an equal one.
build="$(git -C "$root" rev-parse --short HEAD)-$(date -u +%Y%m%d%H%M)"
export MUSIC_TV_BUILD="$build"

cd "$root/apps/tv"
if [[ "${1:-}" == "arm64" ]]; then
  cargo apk build --release --lib --target aarch64-linux-android
elif [[ "${1:-}" == "armv7" ]]; then
  cargo apk build --release --lib --target armv7-linux-androideabi
else
  cargo apk build --release --lib
fi
mkdir -p "$root/dist"
# Swapped in whole, so a TV never downloads a half-copied APK.
cp "$root/target/release/apk/music-tv.apk" "$root/dist/music-tv.apk.partial"
mv -f "$root/dist/music-tv.apk.partial" "$root/dist/music-tv.apk"
# Written after the APK, so a TV that sees the new build downloads the new APK.
echo "$build" >"$root/dist/music-tv.build"
echo "Build $build"
ls -lh "$root/dist/music-tv.apk"
