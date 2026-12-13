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
write crates/sqyre-ports/src/lib.rs <<'EOF'
fn ports() {}
EOF
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {}
EOF
write crates/sqyre-app/Cargo.toml <<'EOF'
[package]
name = "sqyre-app"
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
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
#[deprecated]
fn old() {}
EOF
commit_all shim
fail_range "$ROOT_SHA" HEAD 'compatibility shim'

reset_to "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
#[serde(alias = "old")]
struct Wire {}
EOF
commit_all alias
fail_range "$ROOT_SHA" HEAD 'serde alias'

reset_to "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
pub use old_name as new_name;
pub use current;
EOF
commit_all reexport
fail_range "$ROOT_SHA" HEAD 'pub use alias'

reset_to "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
#[cfg(target_os = "linux")]
pub use platform::Result as NativeResult;
EOF
commit_all cfg-alias
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {
    if cfg!(target_os = "windows") {}
}
EOF
commit_all cfg
fail_range "$ROOT_SHA" HEAD 'cfg!'

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {}
use sqyre_capture::linux::portal;
EOF
commit_all platform
fail_range "$ROOT_SHA" HEAD 'platform capture import'

reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {}
use sqyre_capture::shared_capturer;
EOF
write docs/examples/ui/sample.md <<'EOF'
Test: crates/sqyre-app/src/lib.rs::ui
Test: crates/sqyre-app/src/lib.rs::shared_capturer
EOF
commit_all neutral
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
use sqyre_executor::Runtime;
EOF
commit_all layer
fail_range "$ROOT_SHA" HEAD 'wrong-layer import'

reset_to "$ROOT_SHA"
write crates/sqyre-ports/Cargo.toml <<'EOF'
[dependencies]
sqyre-overlay = "0.1.0"
EOF
commit_all dep
fail_range "$ROOT_SHA" HEAD 'dependency edge on sqyre-overlay'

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

# A cfg! removal that landed only on main must not look like the branch added it.
reset_to "$ROOT_SHA"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {
    if cfg!(windows) {}
}
EOF
commit_all base-cfg
BASE_CFG="$(git -C "$WORKDIR" rev-parse HEAD)"
write crates/sqyre-app/src/lib.rs <<'EOF'
fn ui() {}
EOF
commit_all main-drops-cfg
MAIN_SHA="$(git -C "$WORKDIR" rev-parse HEAD)"
git -C "$WORKDIR" checkout -q -b branch "$BASE_CFG"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
// branch only
EOF
commit_all branch-keeps-cfg
pass_range "$MAIN_SHA" HEAD

reset_to "$ROOT_SHA"
write clippy.toml <<'EOF'
disallowed-methods = [
    { path = "egui::Ui::button", reason = "use widgets::Button::text" },
]
EOF
write crates/next/clippy.toml <<'EOF'
disallowed-methods = [
]
EOF
commit_all clippy-missing-parent
fail_range "$ROOT_SHA" HEAD 'lacks ban egui::Ui::button'

reset_to "$ROOT_SHA"
write clippy.toml <<'EOF'
disallowed-methods = [
    { path = "egui::Ui::button", reason = "use widgets::Button::text" },
]
EOF
write crates/next/clippy.toml <<'EOF'
disallowed-methods = [
    { path = "egui::Ui::button", reason = "use widgets::Button::text" },
    { path = "egui::Panel::left", reason = "renderer-owned panel placement" },
]
EOF
commit_all clippy-parent-chain
pass_range "$ROOT_SHA" HEAD

# Only the derives name __private support paths; the domain and the
# ui crate define them in their lib.rs files.
reset_to "$ROOT_SHA"
write crates/next/sqyre-next-app/src/lib.rs <<'EOF'
use sqyre_next_domain::__private::FieldSpec;
EOF
commit_all private-outside-derive
fail_range "$ROOT_SHA" HEAD 'derive support path outside generated code'

reset_to "$ROOT_SHA"
write crates/next/sqyre-next-ui/src/lib.rs <<'EOF'
pub mod __private {
    pub use crate::view::View;
}
EOF
commit_all private-defining-ui
pass_range "$ROOT_SHA" HEAD

reset_to "$ROOT_SHA"
write crates/next/sqyre-next-fields-derive/src/lib.rs <<'EOF'
let p = quote!(::sqyre_next_domain::__private);
EOF
commit_all private-in-derive
pass_range "$ROOT_SHA" HEAD

# Worktree mode sees an unstaged shim.
reset_to "$ROOT_SHA"
write crates/sqyre-domain/src/lib.rs <<'EOF'
fn domain() {}
#[deprecated]
fn pending() {}
EOF
if out="$(env -u DIFF_BASE "$SCRIPT" 2>&1)"; then
	echo "expected worktree failure" >&2
	exit 1
fi
grep -q 'compatibility shim' <<<"$out"

packet="$("$PACKET" "$ROOT_SHA" HEAD)"
grep -q '# Review packet' <<<"$packet"
grep -q '## Aggregate diff-quality' <<<"$packet"
grep -q 'No commits in range.' <<<"$packet"
grep -q '## Uncommitted' <<<"$packet"
grep -q '#\[deprecated\]' <<<"$packet"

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
