#!/usr/bin/env bash
# Create or replace the pull-request review comment.
# Env: GH_TOKEN, REPO (owner/name), PR_NUMBER. Arg: verdict file.
set -euo pipefail

file="${1:?verdict file}"
: "${REPO:?}"
: "${PR_NUMBER:?}"
: "${GH_TOKEN:?}"

marker='<!-- sqyre-agent-review -->'
body="$(mktemp)"
trap 'rm -f "$body"' EXIT
{
	printf '%s\n\n' "$marker"
	echo "## Agent review"
	echo
	cat "$file"
} >"$body"

bytes="$(wc -c <"$body")"
if ((bytes > 60000)); then
	head -c 60000 "$body" >"${body}.cut"
	printf '\n\n(truncated)\n' >>"${body}.cut"
	mv "${body}.cut" "$body"
fi

id="$(gh api --paginate "repos/${REPO}/issues/${PR_NUMBER}/comments" \
	--jq ".[] | select(.body | contains(\"${marker}\")) | .id" | head -n 1)"
if [[ -n "$id" ]]; then
	gh api -X PATCH "repos/${REPO}/issues/comments/${id}" -F "body=@${body}" >/dev/null
else
	gh api -X POST "repos/${REPO}/issues/${PR_NUMBER}/comments" -F "body=@${body}" >/dev/null
fi
