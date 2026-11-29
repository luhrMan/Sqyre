#!/usr/bin/env bash
# Build the per-commit packet the review agent reads.
# Usage: scripts/review-packet.sh <base> <head>
set -euo pipefail

BASE="${1:?base sha}"
HEAD="${2:?head sha}"
cd "$(git rev-parse --show-toplevel)"

if ! git rev-parse --verify --quiet "${BASE}^{commit}" >/dev/null; then
	echo "review-packet: base commit not found: ${BASE}" >&2
	exit 1
fi
if ! git rev-parse --verify --quiet "${HEAD}^{commit}" >/dev/null; then
	echo "review-packet: head commit not found: ${HEAD}" >&2
	exit 1
fi

MB="$(git merge-base "$BASE" "$HEAD")"
BUDGET=100000
used=0

rubrics_for() {
	local sha="$1" parent="$2" path
	echo "- .cursor/skills/commit-quality-review/SKILL.md"
	local crates=0 ui=0 search=0
	while IFS= read -r path; do
		case "$path" in
		crates/*)
			crates=1
			;;
		esac
		case "$path" in
		crates/sqyre-app/* | crates/sqyre-overlay/* | docs/examples/*)
			ui=1
			;;
		crates/sqyre-executor/src/search/*)
			search=1
			ui=1
			;;
		esac
	done < <(git diff --name-only "$parent" "$sha")
	if ((crates)); then
		echo "- .cursor/rules/crate-boundaries.mdc"
		echo "- .cursor/rules/cross-platform.mdc"
		echo "- .cursor/rules/no-backwards-compatibility.mdc"
		echo "- .cursor/rules/rust-style.mdc"
	fi
	if ((ui)); then
		echo "- .cursor/rules/example-mapping.mdc"
		echo "- .cursor/rules/egui-layout-gotchas.mdc"
		echo "- .cursor/rules/ui-usability.mdc"
	fi
	if ((search)); then
		echo "- .cursor/skills/search-timing-consistency/SKILL.md"
	fi
}

echo "# Review packet"
echo
echo "Base: ${MB}"
echo "Head: ${HEAD}"
echo
echo "## Aggregate diff-quality"
echo
if out="$(scripts/diff-quality.sh "$MB" "$HEAD" 2>&1)"; then
	echo "pass"
else
	printf '%s\n' "$out"
fi
echo

if ! git rev-list --reverse --first-parent "${MB}..${HEAD}" | grep -q .; then
	echo "No commits in range."
	exit 0
fi

while IFS= read -r sha; do
	parent="$(git rev-parse "${sha}^")"
	subject="$(git log -1 --format=%s "$sha")"
	echo "## Commit ${sha}"
	echo
	echo "${subject}"
	echo
	echo "### Rubrics"
	echo
	rubrics_for "$sha" "$parent"
	echo
	echo "### Diff"
	echo
	if ((used >= BUDGET)); then
		echo "(truncated; run \`git diff ${parent} ${sha}\`)"
		echo
		continue
	fi
	diff_text="$(git diff -U3 "$parent" "$sha")"
	if ((${#diff_text} > BUDGET - used)); then
		diff_text="${diff_text:0:BUDGET-used}"
		diff_text="${diff_text}"$'\n'"...(truncated)"
	fi
	used=$((used + ${#diff_text}))
	printf '```\n%s\n```\n\n' "$diff_text"
done < <(git rev-list --reverse --first-parent "${MB}..${HEAD}")
