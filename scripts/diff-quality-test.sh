#!/usr/bin/env bash
# Fixture repo for scripts/diff-quality.sh, the review packet, and the verdict parser.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="${ROOT}/scripts/diff-quality.sh"
VERDICT="${ROOT}/scripts/agent-review-verdict.sh"
PACKET="${ROOT}/scripts/review-packet.sh"
WORKDIR=""
for base in "${ROOT}/target" "${TMPDIR:-}" /tmp; do
	[[ -n "$base" ]] || continue
	mkdir -p "$base" 2>/dev/null || true
	[[ -d "$base" && -w "$base" ]] || continue
	dir="$(mktemp -d "${base}/diff-quality-test.XXXXXX" 2>/dev/null)" || continue
	if echo ok >"${dir}/.probe" 2>/dev/null; then
		rm -f "${dir}/.probe"
		WORKDIR="$dir"
		break
	fi
	rm -rf "$dir"
done
if [[ -z "$WORKDIR" ]]; then
	echo "diff-quality-test: cannot create a temp directory" >&2
	exit 1
fi
trap 'rm -rf "$WORKDIR"' EXIT

git -C "$WORKDIR" init -q -b main
git -C "$WORKDIR" config user.email diff-quality@example.com
git -C "$WORKDIR" config user.name 'diff quality'
cd "$WORKDIR"

write() {
	local path="$1"
	mkdir -p "${WORKDIR}/$(dirname "$path")"
	cat >"${WORKDIR}/${path}"
}

commit_all() {
	git -C "$WORKDIR" add -A
	git -C "$WORKDIR" commit -q -m "$1"
}

pass_range() {
	local base="$1" head="$2" out
	if ! out="$(env -u DIFF_BASE "$SCRIPT" "$base" "$head" 2>&1)"; then
		echo "expected pass ${base}..${head}" >&2
		printf '%s\n' "$out" >&2
		exit 1
	fi
}

fail_range() {
	local base="$1" head="$2" needle="$3" out
	if out="$(env -u DIFF_BASE "$SCRIPT" "$base" "$head" 2>&1)"; then
		echo "expected fail ${base}..${head} (${needle})" >&2
		exit 1
	fi
	if ! grep -q "$needle" <<<"$out"; then
		echo "expected /${needle}/ in:" >&2
		printf '%s\n' "$out" >&2
		exit 1
	fi
}

reset_to() {
	git -C "$WORKDIR" reset --hard -q "$1"
}

write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
EOF
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {}
EOF
write crates/sqyre-executor/src/search/common.rs <<'EOF'
fn search() {}
EOF
write crates/sqyre-match/src/template.rs <<'EOF'
fn perf_budget_secs(release_secs: f64) -> f64 {
    if cfg!(debug_assertions) {
        release_secs * 10.0
    } else {
        release_secs
    }
}
fn timed() {
    let _ = perf_budget_secs(2.0);
}
EOF
write scripts/coverage-floors.json <<'EOF'
{
  "targets": [{ "name": "sqyre-domain", "floor": 83.0 }]
}
EOF
write docs/examples/ui/sample.md <<'EOF'
Test: crates/sqyre-app/src/lib.rs::ui
EOF
commit_all root
ROOT_SHA="$(git -C "$WORKDIR" rev-parse HEAD)"

write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
// comment only
EOF
commit_all good
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write scripts/coverage-floors.json <<'EOF'
{
  "targets": [{ "name": "sqyre-domain", "floor": 80.0 }]
}
EOF
commit_all floor
fail_range "$ROOT_SHA" HEAD 'decreased'

reset_to "$ROOT_SHA"
write scripts/coverage-floors.json <<'EOF'
{
  "targets": [{ "name": "other", "floor": 10.0 }]
}
EOF
commit_all floor-gone
fail_range "$ROOT_SHA" HEAD 'removed floor'

reset_to "$ROOT_SHA"
write crates/sqyre-match/src/template.rs <<'EOF'
fn perf_budget_secs(release_secs: f64) -> f64 {
    if cfg!(debug_assertions) {
        release_secs * 10.0
    } else {
        release_secs
    }
}
fn timed() {
    let _ = perf_budget_secs(3.0);
}
EOF
commit_all budget
fail_range "$ROOT_SHA" HEAD 'perf_budget_secs loosened'

reset_to "$ROOT_SHA"
write crates/sqyre-match/src/template.rs <<'EOF'
fn perf_budget_secs(release_secs: f64) -> f64 {
    if cfg!(debug_assertions) {
        release_secs * 12.0
    } else {
        release_secs
    }
}
fn timed() {
    let _ = perf_budget_secs(2.0);
}
EOF
commit_all multiplier
fail_range "$ROOT_SHA" HEAD 'debug multiplier'

reset_to "$ROOT_SHA"
write crates/sqyre-match/src/template.rs <<'EOF'
fn perf_budget_secs(release_secs: f64) -> f64 {
    if cfg!(debug_assertions) {
        release_secs * 10.0
    } else {
        release_secs
    }
}
fn timed() {
    let _ = perf_budget_secs(1.0);
}
EOF
commit_all tighter
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() { let _ = 1; }
EOF
commit_all ui
fail_range "$ROOT_SHA" HEAD 'Test: citation'

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() { let _ = 1; }
EOF
write docs/examples/ui/sample.md <<'EOF'
Test: crates/sqyre-app/src/lib.rs::ui
Test: crates/sqyre-app/src/lib.rs::ui_again
EOF
commit_all ui-cited
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/tests.rs <<'EOF'
fn only_a_test() {}
EOF
commit_all app-test
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/sqyre-executor/src/search/common.rs <<'EOF'
fn search() { let _ = 1; }
EOF
commit_all search
fail_range "$ROOT_SHA" HEAD 'Test: citation'

reset_to "$ROOT_SHA"
write crates/sqyre-executor/src/search/tests/image.rs <<'EOF'
fn image_case() {}
EOF
commit_all search-test
pass_range "$ROOT_SHA" HEAD

# A floor raised only on main must not look like the branch lowered it.
reset_to "$ROOT_SHA"
write scripts/coverage-floors.json <<'EOF'
{
  "targets": [{ "name": "sqyre-domain", "floor": 90.0 }]
}
EOF
commit_all main-raises-floor
MAIN_SHA="$(git -C "$WORKDIR" rev-parse HEAD)"
git -C "$WORKDIR" checkout -q -b branch "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
// branch only
EOF
commit_all branch-keeps-floor
pass_range "$MAIN_SHA" HEAD

# Worktree mode sees an unstaged change.
reset_to "$ROOT_SHA"
write scripts/coverage-floors.json <<'EOF'
{
  "targets": [{ "name": "sqyre-domain", "floor": 80.0 }]
}
EOF
if out="$(env -u DIFF_BASE "$SCRIPT" 2>&1)"; then
	echo "expected worktree failure" >&2
	exit 1
fi
grep -q 'decreased' <<<"$out"

packet="$("$PACKET" "$ROOT_SHA" HEAD)"
grep -q '# Review packet' <<<"$packet"
grep -q '## Aggregate diff-quality' <<<"$packet"
grep -q 'No commits in range.' <<<"$packet"
grep -q '## Uncommitted' <<<"$packet"
grep -q '"floor": 80.0' <<<"$packet"

pass_verdict() {
	local out
	out="$(mktemp "${WORKDIR}/verdict.XXXXXX")"
	cat >"$out"
	"$VERDICT" "$out"
	rm -f "$out"
}
fail_verdict() {
	local out
	out="$(mktemp "${WORKDIR}/verdict.XXXXXX")"
	cat >"$out"
	if "$VERDICT" "$out"; then
		echo "expected verdict failure" >&2
		rm -f "$out"
		exit 1
	fi
	rm -f "$out"
}

pass_verdict <<'EOF'
Commit quality abc: pass
AGENT_REVIEW_BLOCK=0
EOF
pass_verdict <<'EOF'
Commit quality abc: issues found
Should:
- src/lib.rs:1 — smell — extract it
AGENT_REVIEW_BLOCK=0
EOF
fail_verdict <<'EOF'
Commit quality abc: issues found
Block:
- src/lib.rs:1 — shim — delete it
AGENT_REVIEW_BLOCK=1
EOF
fail_verdict <<'EOF'
Commit quality abc: pass
AGENT_REVIEW_BLOCK=1
EOF
fail_verdict <<'EOF'
Commit quality abc: issues found
Block:
- src/lib.rs:1 — shim — delete it
AGENT_REVIEW_BLOCK=0
EOF
fail_verdict <<'EOF'
Commit quality abc: pass
EOF

echo "diff-quality-test: pass"
