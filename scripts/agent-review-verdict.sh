#!/usr/bin/env bash
# Exit 1 when a review verdict contains a Block finding.
# A missing AGENT_REVIEW_BLOCK line is also a failure (the reviewer did not finish).
# Block wins if the flag and the bullets disagree.
set -euo pipefail

if [[ "${1:-}" == "--self-test" ]]; then
	echo "run scripts/diff-quality-test.sh" >&2
	exit 1
fi

file="${1:?verdict file}"
[[ -f "$file" ]] || {
	echo "agent-review-verdict: missing ${file}" >&2
	exit 1
}

flag="$(grep -E '^AGENT_REVIEW_BLOCK=[01][[:space:]]*$' "$file" | tail -n 1 || true)"
flag="${flag#AGENT_REVIEW_BLOCK=}"
flag="${flag//[[:space:]]/}"

bullets="$(awk '
	BEGIN { block = 0 }
	/^Block:[[:space:]]*$/ { block = 1; next }
	/^Should:[[:space:]]*$/ || /^Note:[[:space:]]*$/ || /^Commit quality / || /^AGENT_REVIEW_BLOCK=/ {
		block = 0
	}
	block && /^[[:space:]]*-[[:space:]]+/ {
		line = $0
		sub(/^[[:space:]]*-[[:space:]]+/, "", line)
		if (line ~ /^(none|n\/a|—|-)$/) next
		print line
	}
' "$file")"

if [[ -z "$flag" ]]; then
	echo "agent-review-verdict: missing AGENT_REVIEW_BLOCK" >&2
	exit 1
fi
if [[ -n "$bullets" || "$flag" == "1" ]]; then
	echo "agent-review-verdict: block" >&2
	exit 1
fi
echo "agent-review-verdict: pass"
