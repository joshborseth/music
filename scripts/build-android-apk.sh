#!/usr/bin/env bash
# Builds the native Android phone app (apps/android) into dist/music-android.apk.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"

variant="${1:-release}"
case "$variant" in
  release) task="assembleRelease"; apk="apps/android/app/build/outputs/apk/release/app-release.apk" ;;
  debug) task="assembleDebug"; apk="apps/android/app/build/outputs/apk/debug/app-debug.apk" ;;
  *)
    echo "Usage: $0 [release|debug]" >&2
    exit 2
    ;;
esac

(cd "$repo_root/apps/android" && ./gradlew "$task" --console=plain)
mkdir -p "$repo_root/dist"
cp "$repo_root/$apk" "$repo_root/dist/music-android.apk.partial"
mv -f "$repo_root/dist/music-android.apk.partial" "$repo_root/dist/music-android.apk"
echo "Built $repo_root/dist/music-android.apk"
