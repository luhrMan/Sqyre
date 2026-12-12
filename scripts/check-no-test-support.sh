#!/usr/bin/env bash
# Fail when a normal (non-dev) dependency activates `test-support`.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

out="$(mktemp)"
trap 'rm -f "$out"' EXIT

# `normal,features` shows feature edges on dependencies reached without dev
# dependencies. Cargo prints `foo feature "test-support"` when a normal edge
# activates it; packages merely declaring an optional feature are not printed.
if ! cargo tree --workspace -e normal,features >"$out"; then
	echo "check-no-test-support: cargo tree failed" >&2
	cat "$out" >&2
	exit 1
fi

if grep -n 'test-support' "$out"; then
	echo "check-no-test-support: test-support activated on a normal dependency" >&2
	exit 1
fi
