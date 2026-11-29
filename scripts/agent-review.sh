#!/usr/bin/env bash
# Local read-only review of commits since the merge-base with main.
# Block findings exit 1. Should findings are printed and do not fail.
# Tests set AGENT_REVIEW_RESULT_FILE to a verdict file and skip the agent CLI.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
mkdir -p "${ROOT}/target/tmp"
export TMPDIR="${ROOT}/target/tmp"

resolve_base() {
	if [[ -n "${AGENT_REVIEW_BASE:-}" ]]; then
		printf '%s\n' "$AGENT_REVIEW_BASE"
		return
	fi
	local ref mb
	for ref in origin/main main; do
		if git rev-parse --verify --quiet "${ref}^{commit}" >/dev/null; then
			if mb="$(git merge-base HEAD "$ref" 2>/dev/null)"; then
				printf '%s\n' "$mb"
				return
			fi
		fi
	done
	echo "agent-review: no main branch to compare" >&2
	return 1
}

BASE="$(resolve_base)"
HEAD="${AGENT_REVIEW_HEAD:-HEAD}"
if ! git rev-parse --verify --quiet "${BASE}^{commit}" >/dev/null; then
	echo "agent-review: base commit not found: ${BASE}" >&2
	exit 1
fi
if ! git rev-parse --verify --quiet "${HEAD}^{commit}" >/dev/null; then
	echo "agent-review: head commit not found: ${HEAD}" >&2
	exit 1
fi
BASE="$(git merge-base "$BASE" "$HEAD")"

commits="$(git rev-list --count "${BASE}..${HEAD}")"
if [[ "$commits" == 0 && -z "$(git status --porcelain --untracked-files=normal)" ]]; then
	echo "agent-review: nothing to review"
	exit 0
fi

packet="${ROOT}/target/agent-review-packet.md"
verdict="${ROOT}/target/agent-review-verdict.md"
"${ROOT}/scripts/review-packet.sh" "$BASE" "$HEAD" >"$packet"

before="$(git status --porcelain --untracked-files=normal)"
if [[ -n "${AGENT_REVIEW_RESULT_FILE:-}" ]]; then
	cp "$AGENT_REVIEW_RESULT_FILE" "$verdict"
else
	if ! command -v agent >/dev/null 2>&1; then
		echo "agent-review: agent CLI not found (install the Cursor agent CLI)" >&2
		exit 1
	fi
	raw="$(mktemp "${TMPDIR}/agent-review.XXXXXX")"
	prompt="$(cat "${ROOT}/scripts/agent-review-prompt.md")"
	agent --mode ask --print --output-format json --trust --sandbox enabled \
		--workspace "$ROOT" \
		"${prompt}

Read target/agent-review-packet.md and reply with the verdict only." >"$raw"
	python3 - "$raw" "$verdict" <<'PY'
import json, sys
raw, dest = sys.argv[1], sys.argv[2]
with open(raw, encoding="utf-8") as fh:
    data = json.load(fh)
result = data.get("result")
if not isinstance(result, str) or not result.strip():
    sys.stderr.write("agent-review: agent response had no result\n")
    sys.exit(1)
if not result.endswith("\n"):
    result += "\n"
with open(dest, "w", encoding="utf-8") as fh:
    fh.write(result)
PY
	rm -f "$raw"
fi

cat "$verdict"
after="$(git status --porcelain --untracked-files=normal)"
if [[ "$before" != "$after" ]]; then
	echo "agent-review: the reviewer modified the worktree" >&2
	git status --short
	exit 1
fi
"${ROOT}/scripts/agent-review-verdict.sh" "$verdict"
