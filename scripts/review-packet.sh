#!/usr/bin/env bash
# Build the per-commit packet a local review reads.
# Usage: scripts/review-packet.sh <base> <head>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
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
WORKTREE_BUDGET=20000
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
	done < <(git diff --name-only "$parent" "$sha") || true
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

append_capped() {
	local budget="$1" text="$2"
	if ((${#text} > budget)); then
		text="${text:0:budget}"
		text="${text}"$'\n'"...(truncated)"
	fi
	printf '```\n%s\n```\n\n' "$text"
}

echo "# Review packet"
echo
echo "Base: ${MB}"
echo "Head: ${HEAD}"
echo
echo "## Aggregate diff-quality"
echo
if out="$(env -u DIFF_BASE "${SCRIPT_DIR}/diff-quality.sh" "$MB" "$HEAD" 2>&1)"; then
	echo "pass"
else
	printf '%s\n' "$out"
fi
echo
echo "## Graphify"
echo
if [[ ! -f graphify-out/graph.json ]] || ! command -v graphify >/dev/null 2>&1; then
	echo "unavailable"
else
	mapfile -t paths < <(
		git diff --name-only "$MB" "$HEAD"
		git diff --name-only HEAD
		git ls-files --others --exclude-standard
	)
	ordered=()
	declare -A seen=()
	consider() {
		local path="$1"
		[[ -n "$path" ]] || return 0
		[[ -n "${seen[$path]:-}" ]] && return 0
		seen[$path]=1
		ordered+=("$path")
	}
	for path in "${paths[@]}"; do
		case "$path" in
		crates/*.rs) consider "$path" ;;
		esac
	done
	for path in "${paths[@]}"; do
		case "$path" in
		crates/*) consider "$path" ;;
		esac
	done
	for path in "${paths[@]}"; do
		consider "$path"
	done
	seeds=()
	for path in "${ordered[@]}"; do
		seeds+=(--seed "$path")
		if ((${#seeds[@]} >= 16)); then
			break
		fi
	done
	if ((${#seeds[@]} == 0)); then
		echo "no changed files"
	elif ! graphify query "neighbors of the changed files" --depth 1 --budget 1200 "${seeds[@]}" 2>&1; then
		echo "graphify query failed"
	fi
fi
echo

if ! git rev-list --reverse --first-parent "${MB}..${HEAD}" | grep -q .; then
	echo "No commits in range."
	echo
else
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
		room=$((BUDGET - used))
		if ((${#diff_text} > room)); then
			diff_text="${diff_text:0:room}"
			diff_text="${diff_text}"$'\n'"...(truncated)"
		fi
		used=$((used + ${#diff_text}))
		printf '```\n%s\n```\n\n' "$diff_text"
	done < <(git rev-list --reverse --first-parent "${MB}..${HEAD}")
fi

is_text() {
	if IFS= read -r -d '' _ <"$1"; then
		return 1
	fi
	return 0
}

echo "## Uncommitted"
echo
if [[ -z "$(git status --porcelain --untracked-files=normal)" ]]; then
	echo "none"
	exit 0
fi
worktree="$(git diff -U3 HEAD)"
while IFS= read -r path; do
	[[ -n "$path" && -f "$path" ]] || continue
	bytes="$(wc -c <"$path" | tr -d '[:space:]')"
	if ((bytes > 32768)) || ! is_text "$path"; then
		worktree+=$'\n'"--- ${path} --- (skipped)"
		continue
	fi
	worktree+=$'\n'"--- ${path} ---"$'\n'"$(cat "$path")"
done < <(git ls-files --others --exclude-standard) || true
append_capped "$WORKTREE_BUDGET" "$worktree"
