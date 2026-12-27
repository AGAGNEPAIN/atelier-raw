#!/bin/sh
# Construit l'application Android : le cœur Rust, puis l'APK.
# « build.sh release » : l'APK publié ; sans rien : celui de mise au point.
set -e
cd "$(dirname "$0")"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | tail -1)}"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"
(cd rust && cargo ndk -t arm64-v8a -P 29 -o ../app/src/main/jniLibs build --release)
variant="${1:-debug}"
case "$variant" in
    release) task=assembleRelease ;;
    debug) task=assembleDebug ;;
    *) echo "usage: build.sh [debug|release]" >&2; exit 1 ;;
esac
./gradlew --quiet "$task"
ls -lh "app/build/outputs/apk/$variant/app-$variant.apk"
