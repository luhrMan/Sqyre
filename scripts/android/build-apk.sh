#!/usr/bin/env bash
# Build the sideloadable Android APK: Rust cdylib via cargo-ndk, then the Gradle shell.
#
# Needs ANDROID_HOME, ANDROID_NDK_HOME, cargo-ndk, gradle, JDK 17 (all in the
# devcontainer). The ocrs ONNX models are embedded into libsqyre_app.so via
# include_bytes! (assets/ocr-models/, see scripts/download-ocr-models.sh).
#
# Env:
#   ANDROID_FEATURES  sqyre-app features (default: native-runtime,overlay-buttons;
#                     empty = editor only, `--no-default-features`)
#   ANDROID_PROFILE   debug | release (default: debug)
#   ANDROID_ABIS      space-separated ABIs: arm64-v8a, x86_64 (default: both; x86_64 is
#                     for the emulator)
#   ANDROID_FLAVOR    default | next (default: default). `next` sideloads
#                     beside the shipped app: com.sqyre.next over the new
#                     tree's libsqyre_next_app.so (sqyre-next-app), output
#                     bin/sqyre-next-$PROFILE.apk instead of bin/sqyre-$PROFILE.apk.
set -euo pipefail
_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib/repo-root.sh
. "$_here/../lib/repo-root.sh"

FEATURES="${ANDROID_FEATURES-native-runtime,overlay-buttons}"
PROFILE="${ANDROID_PROFILE:-debug}"
ABIS="${ANDROID_ABIS:-arm64-v8a x86_64}"
FLAVOR="${ANDROID_FLAVOR:-default}"
MIN_SDK=29

case "$FLAVOR" in
default)
	CARGO_PACKAGE="sqyre-app"
	LIB_NAME="sqyre_app"
	JNI_FLAVOR_DIR="default"
	OUT_NAME="sqyre-$PROFILE.apk"
	;;
next)
	CARGO_PACKAGE="sqyre-next-app"
	LIB_NAME="sqyre_next_app"
	JNI_FLAVOR_DIR="next"
	OUT_NAME="sqyre-next-$PROFILE.apk"
	FEATURES=""
	;;
*)
	echo "ANDROID_FLAVOR must be default or next (got $FLAVOR)" >&2
	exit 1
	;;
esac

for tool in cargo-ndk gradle; do
	command -v "$tool" >/dev/null 2>&1 || {
		echo "$tool not found (open the devcontainer, or see docs/ANDROID.md)" >&2
		exit 1
	}
done
: "${ANDROID_HOME:?ANDROID_HOME is not set}"
: "${ANDROID_NDK_HOME:?ANDROID_NDK_HOME is not set}"

cargo_args=(build -p "$CARGO_PACKAGE" --lib --no-default-features)
if [ -n "$FEATURES" ]; then
	cargo_args+=(--features "$FEATURES")
fi
if [ "$PROFILE" = release ]; then
	cargo_args+=(--release)
fi

ndk_targets=()
for abi in $ABIS; do
	ndk_targets+=(-t "$abi")
done

# OCR models are embedded at compile time — required for cargo ndk.
model_dir="$REPO_ROOT/assets/ocr-models"
[ -f "$model_dir/text-detection.onnx" ] && [ -f "$model_dir/text-recognition.onnx" ] ||
	bash "$REPO_ROOT/scripts/download-ocr-models.sh"

ASSETS="$REPO_ROOT/android/app/src/main/assets"
rm -rf "$ASSETS"

JNI_LIBS="$REPO_ROOT/android/app/src/$JNI_FLAVOR_DIR/jniLibs"
rm -rf "$JNI_LIBS"
(cd "$REPO_ROOT" && cargo ndk "${ndk_targets[@]}" --platform "$MIN_SDK" -o "$JNI_LIBS" "${cargo_args[@]}")

# cargo-ndk also copies transitive .so deps (ocrs/rten); the app itself must be a cdylib.
for abi in $ABIS; do
	[ -f "$JNI_LIBS/$abi/lib$LIB_NAME.so" ] || {
		echo "missing $JNI_LIBS/$abi/lib$LIB_NAME.so ($CARGO_PACKAGE [lib] needs crate-type cdylib)" >&2
		exit 1
	}
done

case "$FLAVOR" in
default) flavor_cap=Default ;;
next) flavor_cap=Next ;;
esac
if [ "$PROFILE" = release ]; then
	gradle_task="assemble${flavor_cap}Release"
else
	gradle_task="assemble${flavor_cap}Debug"
fi
(cd "$REPO_ROOT/android" && gradle --no-daemon "$gradle_task")

mkdir -p "$REPO_ROOT/bin"
apk="$(find "$REPO_ROOT/android/app/build/outputs/apk/$FLAVOR/$PROFILE" -name '*.apk' | head -n 1)"
[ -n "$apk" ] || {
	echo "no APK produced under android/app/build/outputs/apk/$FLAVOR/$PROFILE" >&2
	exit 1
}
cp "$apk" "$REPO_ROOT/bin/$OUT_NAME"
echo "APK: $REPO_ROOT/bin/$OUT_NAME"
