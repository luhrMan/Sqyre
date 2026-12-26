#!/usr/bin/env bash
# shellcheck shell=bash
# Sqyre's version: `version` in the root Cargo.toml, as MAJOR.MINOR.PATCH.
#
# CI gives a release its number (`sqyre-dev release-plan`) and passes it on as
# RELEASE_VERSION. These helpers stay in shell: the Flatpak builds in an image
# without cargo.
#
# Requires: REPO_ROOT (source repo-root.sh first).

# The version written in Cargo.toml.
workspace_version() {
  local version
  version="$(sed -n 's/^version = "\([0-9]*\.[0-9]*\.[0-9]*\)"$/\1/p' "$REPO_ROOT/Cargo.toml")"
  if [ -z "$version" ]; then
    echo "version.sh: no MAJOR.MINOR.PATCH version in $REPO_ROOT/Cargo.toml" >&2
    return 1
  fi
  printf '%s\n' "$version"
}

# What a build calls itself: RELEASE_VERSION when releasing, else a -dev version,
# which never updates itself.
build_version() {
  if [ -n "${RELEASE_VERSION:-}" ]; then
    printf '%s\n' "$RELEASE_VERSION"
  else
    local version
    version="$(workspace_version)" || return 1
    printf '%s-dev\n' "$version"
  fi
}

# CHANGELOG.md's section for the version $1 (MAJOR.MINOR.PATCH), without its heading.
changelog_section() {
  local line="${1%.*}" section
  section="$(awk -v heading="## $line" '
    /^## / { inside = ($0 == heading); next }
    inside && (NF || started) { started = 1; print }
  ' "$REPO_ROOT/CHANGELOG.md")"
  if [ -z "$section" ]; then
    echo "version.sh: CHANGELOG.md has no notes under '## $line'" >&2
    return 1
  fi
  printf '%s\n' "$section"
}
