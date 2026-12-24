#!/usr/bin/env bash
# shellcheck shell=bash
# Sqyre's version: `version` in the root Cargo.toml, as MAJOR.MINOR.PATCH.
#
# Releases take MAJOR.MINOR from there and the next free PATCH, so a release needs
# no version commit. Tags from before 3.0 are dates (v2026.11.26) and are ignored.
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

# Every release tag, oldest version first.
release_tags() {
  git -C "$REPO_ROOT" tag -l | { grep -E '^v[0-9]{1,3}\.[0-9]+\.[0-9]+$' || true; } | sort -V
}

latest_release_tag() {
  release_tags | tail -n 1
}

# The version the next release gets.
next_release_version() {
  local version line latest last_patch
  version="$(workspace_version)" || return 1
  line="${version%.*}"
  latest="$(latest_release_tag)"
  if [ -n "$latest" ] &&
    [ "$(printf '%s\n' "$line" "$(cut -d. -f1,2 <<<"${latest#v}")" | sort -V | tail -n 1)" != "$line" ]; then
    echo "version.sh: Cargo.toml says $version, but $latest is already released" >&2
    return 1
  fi
  last_patch="$(release_tags | sed -n "s/^v${line//./\\.}\.\([0-9]*\)$/\1/p" | tail -n 1)"
  if [ -n "$last_patch" ] && [ "$last_patch" -ge "${version##*.}" ]; then
    version="$line.$((last_patch + 1))"
  fi
  printf '%s\n' "$version"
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
