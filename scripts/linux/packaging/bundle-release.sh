#!/usr/bin/env bash
# Build a portable Linux release directory.
#
# Output layout (under bin/<bundle-name>/):
#   <binary>       — release binary ($ORIGIN/lib rpath; OCR models embedded)
#   lib/           — linked .so deps (walked via ldd)
#
# Env overrides:
#   SQYRE_PACKAGE         — cargo package (default: sqyre-app; sqyre-next-app
#                           builds the new tree's sqyre-next binary)
#   SQYRE_BUNDLE_NAME     — directory under bin/ (default: sqyre-bundle)
#   SQYRE_APP_FEATURES    — cargo feature flags (default: --features portal-capture)
#   CARGO_TARGET_DIR      — where <profile>/<binary> is built
#   SQYRE_CARGO_PROFILE   — cargo profile (default: dist — LTO shipping opts)
#   SQYRE_BUNDLE_SKIP_BUILD=1 — skip cargo; use existing binary
#
# Run from repo root: make release-bundle
# Fast prototype: make dev → bin/sqyre-dev/ (release profile, no LTO)
# Heap-profile variant: make release-bundle-dhat → bin/sqyre-bundle-dhat/
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib/repo-root.sh
. "$SCRIPT_DIR/../../lib/repo-root.sh"

have_cmd() { command -v "$1" >/dev/null 2>&1; }

need_cmd() {
  if ! have_cmd "$1"; then
    echo "ERROR: $1 not found (required for release-bundle)." >&2
    exit 1
  fi
}

need_cmd cargo
need_cmd patchelf
need_cmd ldd
need_cmd readlink
need_cmd file

# Package to build (Gate 4, structure/README.md): default is the shipped
# app, byte-for-byte the old behaviour; sqyre-next-app is the sideloaded
# new tree. New crates carry no features but test-support/sandbox (the
# next-skeleton lock), so for the new tree portal capture is enabled on
# the kept crates selected alongside it: cargo applies each feature name
# to the selected packages that declare it (sqyre-capture/sqyre-probe:
# portal-capture, sqyre-hotkeys: portal-shortcuts).
SQYRE_PACKAGE="${SQYRE_PACKAGE:-sqyre-app}"
case "$SQYRE_PACKAGE" in
  sqyre-app)
    SQYRE_BINARY="sqyre"
    SQYRE_PACKAGES="-p sqyre-app"
    DEFAULT_FEATURES="--features portal-capture"
    ;;
  sqyre-next-app)
    SQYRE_BINARY="sqyre-next"
    SQYRE_PACKAGES="-p sqyre-next-app -p sqyre-capture -p sqyre-probe -p sqyre-hotkeys"
    DEFAULT_FEATURES="--features portal-capture,portal-shortcuts"
    ;;
  *)
    echo "SQYRE_PACKAGE must be sqyre-app or sqyre-next-app (got $SQYRE_PACKAGE)" >&2
    exit 1
    ;;
esac
export SQYRE_PACKAGE SQYRE_BINARY SQYRE_PACKAGES

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
CARGO_PROFILE="${SQYRE_CARGO_PROFILE:-dist}"
BUNDLE_NAME="${SQYRE_BUNDLE_NAME:-sqyre-bundle}"
BUNDLE_DIR="$REPO_ROOT/bin/$BUNDLE_NAME"
LIB_DIR="$BUNDLE_DIR/lib"
BINARY_SRC="$TARGET_DIR/$CARGO_PROFILE/$SQYRE_BINARY"
BINARY_DST="$BUNDLE_DIR/$SQYRE_BINARY"

# Prefer workspace-local rustup/cargo when present.
if [ -z "${CARGO_HOME:-}" ] && [ -x "$REPO_ROOT/.cargo-home/bin/cargo" ]; then
  export CARGO_HOME="$REPO_ROOT/.cargo-home"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if [ -z "${RUSTUP_HOME:-}" ] && [ -d "$REPO_ROOT/.rustup-home" ]; then
  export RUSTUP_HOME="$REPO_ROOT/.rustup-home"
fi

SQYRE_APP_FEATURES="${SQYRE_APP_FEATURES:-$DEFAULT_FEATURES}"

# OCR models are embedded via include_bytes! — required at compile time.
if [ ! -f "$REPO_ROOT/assets/ocr-models/text-detection.onnx" ] ||
  [ ! -f "$REPO_ROOT/assets/ocr-models/text-recognition.onnx" ]; then
  "$REPO_ROOT/scripts/download-ocr-models.sh"
fi

if [ "${SQYRE_BUNDLE_SKIP_BUILD:-}" != "1" ]; then
  echo "Building $CARGO_PROFILE binary ($SQYRE_APP_FEATURES)…"
  (
    cd "$REPO_ROOT"
    # Intentionally unquoted: packages/features strings are cargo args.
    # shellcheck disable=SC2086
    cargo build $SQYRE_PACKAGES --profile "$CARGO_PROFILE" $SQYRE_APP_FEATURES ${CARGO_FLAGS:-}
  )
fi

if [ ! -x "$BINARY_SRC" ]; then
  echo "ERROR: missing $BINARY_SRC after cargo build" >&2
  exit 1
fi

rm -rf "$BUNDLE_DIR"
mkdir -p "$LIB_DIR"

cp -f "$BINARY_SRC" "$BINARY_DST"
chmod 755 "$BINARY_DST"
# Strip only the bundled copy — leave cargo target/ symbols for local debugging.
if have_cmd strip; then
  strip --strip-unneeded "$BINARY_DST" || true
fi

# Core glibc / dynamic linker — leave to the host.
is_system_lib() {
  case "$(basename "$1")" in
    ld-linux*.so.*|linux-vdso.so.*|libc.so.*|libm.so.*|libpthread.so.*|libdl.so.*|librt.so.*|libresolv.so.*|libutil.so.*)
      return 0
      ;;
  esac
  return 1
}

# PipeWire / ALSA must match the host plugin tree (portal capture + cue audio).
is_host_audio_stack_lib() {
  case "$(basename "$1")" in
    libpipewire*.so.*|libspa-*.so.*|libasound*.so.*)
      return 0
      ;;
  esac
  return 1
}

# Copy a shared library and any same-directory version symlinks (soname chain).
copy_lib_family() {
  local resolved="$1"
  [ -e "$resolved" ] || return 0
  resolved="$(readlink -f "$resolved")"
  local libdir
  libdir="$(dirname "$resolved")"
  local base="${resolved##*/}"
  # Strip trailing .so.* to find the family prefix (libfoo.so).
  local prefix="${base%%.so*}.so"

  shopt -s nullglob
  for candidate in "$libdir/$prefix"*; do
    local name="${candidate##*/}"
    [ -e "$LIB_DIR/$name" ] && continue
    cp -a "$candidate" "$LIB_DIR/"
  done
  shopt -u nullglob
}

declare -A SEEN=()

add_deps_from() {
  local obj="$1"
  [ -f "$obj" ] || return 0

  local dep resolved name
  while IFS= read -r dep; do
    [ -n "$dep" ] || continue
    [ -f "$dep" ] || continue
    is_system_lib "$dep" && continue
    is_host_audio_stack_lib "$dep" && continue
    resolved="$(readlink -f "$dep")"
    name="$(basename "$dep")"
    [ -n "${SEEN[$name]:-}" ] && continue
    SEEN[$name]=1
    copy_lib_family "$resolved"
    add_deps_from "$resolved"
  done < <(ldd "$obj" 2>/dev/null | awk '/=> \// { print $3; next } /^\// { print $1 }')
}

add_deps_from "$BINARY_DST"

patchelf --force-rpath --set-rpath '$ORIGIN/lib' "$BINARY_DST"

# Transitive deps do not inherit the
# executable RUNPATH; each bundled .so needs $ORIGIN so its NEEDED chain
# resolves inside lib/.
is_elf_shared() {
  file -b "$1" 2>/dev/null | grep -qE 'ELF .*shared object'
}

while IFS= read -r -d '' elf; do
  is_elf_shared "$elf" || continue
  patchelf --force-rpath --set-rpath '$ORIGIN' "$elf"
done < <(find "$LIB_DIR" -maxdepth 1 -type f -print0)

# Smoke-check: bundled libs satisfy NEEDED entries on the binary and bundled .so files.
missing=""
check_needed() {
  local elf="$1"
  local needed
  while IFS= read -r needed; do
    [ -n "$needed" ] || continue
    is_system_lib "$needed" && continue
    is_host_audio_stack_lib "$needed" && continue
    case "$needed" in
      libstdc++.so.*|libgcc_s.so.*|libgomp.so.*) continue ;;
    esac
    if [ ! -e "$LIB_DIR/$needed" ]; then
      missing="${missing:+$missing, }$needed (from $(basename "$elf"))"
    fi
  done < <(patchelf --print-needed "$elf" 2>/dev/null || true)
}

check_needed "$BINARY_DST"
while IFS= read -r -d '' elf; do
  is_elf_shared "$elf" || continue
  check_needed "$elf"
done < <(find "$LIB_DIR" -maxdepth 1 -type f -print0)
if [ -n "$missing" ]; then
  echo "ERROR: bundle missing libraries: $missing" >&2
  exit 1
fi

echo "Bundled release: $BUNDLE_DIR"
echo "  $SQYRE_BINARY $(du -h "$BINARY_DST" | cut -f1)"
echo "  lib/      $(find "$LIB_DIR" -maxdepth 1 -type f -o -type l | wc -l) shared objects"
echo "  (ocrs models embedded in the binary)"
echo ""
case "$SQYRE_APP_FEATURES" in
  *dhat-heap*)
    echo "Heap profile build (dhat-heap): slower allocs; quit cleanly to write dhat-heap.json in cwd."
    echo "Run:  cd <workdir> && SQYRE_MEM=1 $BUNDLE_DIR/$SQYRE_BINARY"
    echo "View: https://nnethercote.github.io/dh_view/dh_view.html"
    ;;
  *)
    echo "Run: $BUNDLE_DIR/$SQYRE_BINARY"
    ;;
esac
