#!/usr/bin/env bash
# Diff-scoped quality gate. Flags additions that still compile:
# wrong-layer imports, compat shims, runtime cfg! platform checks,
# lowered coverage floors, loosened perf budgets, and app/search
# behavior changes that do not cite a new Example Map test.
#
# Usage:
#   scripts/diff-quality.sh                 # merge-base(main)..worktree
#   DIFF_BASE=<sha> scripts/diff-quality.sh
#   scripts/diff-quality.sh <base> <head>   # two commits (ignores worktree)
#
# The base is resolved to the merge-base with the tree under review, so a
# branch that is behind main is not judged on main's commits.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

BASE_ARG="${1:-}"
HEAD_ARG="${2:-}"

resolve_base() {
	if [[ -n "$BASE_ARG" ]]; then
		printf '%s\n' "$BASE_ARG"
		return
	fi
	if [[ -n "${DIFF_BASE:-}" && ! "${DIFF_BASE}" =~ ^0+$ ]]; then
		printf '%s\n' "$DIFF_BASE"
		return
	fi
	local ref mb
	for ref in origin/main main; do
		if git rev-parse --verify --quiet "$ref^{commit}" >/dev/null; then
			if mb="$(git merge-base HEAD "$ref" 2>/dev/null)"; then
				printf '%s\n' "$mb"
				return
			fi
		fi
	done
	printf '%s\n' HEAD
}

BASE="$(resolve_base)"
if ! git rev-parse --verify --quiet "${BASE}^{commit}" >/dev/null; then
	echo "diff-quality: base commit not found: ${BASE}" >&2
	exit 1
fi
BASE="$(git rev-parse "${BASE}^{commit}")"

HEAD_TREE=""
if [[ -n "$HEAD_ARG" ]]; then
	if ! git rev-parse --verify --quiet "${HEAD_ARG}^{commit}" >/dev/null; then
		echo "diff-quality: head commit not found: ${HEAD_ARG}" >&2
		exit 1
	fi
	HEAD_TREE="$(git rev-parse "${HEAD_ARG}^{commit}")"
	EFFECTIVE="$(git merge-base "$BASE" "$HEAD_TREE")"
else
	EFFECTIVE="$(git merge-base "$BASE" HEAD)"
fi

reports=()
report() { reports+=("diff-quality: $*"); }

make_tmp() {
	local base dir
	for base in "$(git rev-parse --show-toplevel)/target" "${TMPDIR:-}" /tmp; do
		[[ -n "$base" ]] || continue
		mkdir -p "$base" 2>/dev/null || true
		[[ -d "$base" && -w "$base" ]] || continue
		dir="$(mktemp -d "${base}/diff-quality.XXXXXX" 2>/dev/null)" || continue
		if echo ok >"${dir}/.probe" 2>/dev/null; then
			rm -f "${dir}/.probe"
			printf '%s\n' "$dir"
			return 0
		fi
		rm -rf "$dir"
	done
	echo "diff-quality: cannot create a temp directory" >&2
	return 1
}

tmp="$(make_tmp)"
trap 'rm -rf "$tmp"' EXIT
oldblob="${tmp}/old"
newblob="${tmp}/new"

added_lines() {
	local old="$1" new="$2"
	if [[ ! -s "$old" ]]; then
		cat "$new"
		return
	fi
	if [[ ! -s "$new" ]]; then
		return
	fi
	awk 'NR == FNR { c[$0]++; next } { if (c[$0] > 0) c[$0]--; else print }' "$old" "$new"
}

is_text() {
	# read -d '' succeeds only when a NUL is present. grep treats a NUL
	# pattern as an empty pattern and would match every line.
	if IFS= read -r -d '' _ <"$1"; then
		return 1
	fi
	return 0
}

blob_to() {
	local rev="$1" path="$2" dest="$3"
	if git cat-file -e "${rev}:${path}" 2>/dev/null; then
		git show "${rev}:${path}" >"$dest"
	else
		: >"$dest"
	fi
}

flag_added() {
	local file="$1" old="$2" new="$3" regex="$4" why="$5" line
	while IFS= read -r line || [[ -n "$line" ]]; do
		[[ -z "$line" ]] && continue
		if [[ "$line" =~ $regex ]]; then
			report "${file}: ${why}: ${line:0:180}"
		fi
	done < <(added_lines "$old" "$new" || true) || true
}

pub_use_as_statements() {
	# Unconditional `pub use old as new` is a compat shim. A `#[cfg]`-gated
	# alias is the platform public name (see NativeHotkeyChooserResult).
	awk '
		function emit() {
			gsub(/[[:space:]]+/, " ", buf)
			if (buf ~ / as / && attrs !~ /#\[cfg/) print buf
		}
		{
			line = $0
			sub(/\/\/.*/, "", line)
			if (line ~ /^[[:space:]]*$/) next
			if (buf != "") {
				buf = buf " " line
				if (index(buf, ";") > 0) { emit(); buf = ""; attrs = "" }
				next
			}
			if (line ~ /^[[:space:]]*#\[/) {
				attrs = attrs " " line
				next
			}
			if (line ~ /pub[[:space:]]+use[[:space:]]/) {
				buf = line
				if (index(buf, ";") > 0) { emit(); buf = "" }
				attrs = ""
				next
			}
			attrs = ""
		}
	' "$1"
}

extract_floors() {
	awk '
		match($0, /"name"[[:space:]]*:[[:space:]]*"[^"]+"/) {
			s = substr($0, RSTART, RLENGTH)
			sub(/.*"name"[[:space:]]*:[[:space:]]*"/, "", s)
			sub(/"$/, "", s)
			name = s
		}
		match($0, /"path"[[:space:]]*:[[:space:]]*"[^"]+"/) {
			s = substr($0, RSTART, RLENGTH)
			sub(/.*"path"[[:space:]]*:[[:space:]]*"/, "", s)
			sub(/"$/, "", s)
			path = s
		}
		match($0, /"floor"[[:space:]]*:[[:space:]]*[0-9]+(\.[0-9]+)?/) {
			s = substr($0, RSTART, RLENGTH)
			sub(/.*"floor"[[:space:]]*:[[:space:]]*/, "", s)
			if (name != "") print name "\t" s "\t" path
			name = ""
			path = ""
		}
	' "$1"
}

dep_present() {
	local file="$1" crate="$2"
	grep -Eq "^[[:space:]]*${crate}([[:space:]]*[.][A-Za-z0-9_-]+)?[[:space:]]*=" "$file"
}

is_test_rs() {
	local p="$1" base
	base="$(basename "$p")"
	case "$base" in
	tests.rs | *_tests.rs | test_*.rs) return 0 ;;
	esac
	case "$p" in
	*/tests/*) return 0 ;;
	esac
	return 1
}

is_trigger() {
	local p="$1"
	[[ "$p" == *.rs ]] || return 1
	is_test_rs "$p" && return 1
	[[ "$p" == crates/sqyre-app/src/* || "$p" == crates/sqyre-executor/src/search/* ]]
}

declare -A trigger_set=()
citation_added=0

note_trigger() {
	local path="$1" stat=""
	is_trigger "$path" || return 0
	if [[ -n "$HEAD_TREE" ]]; then
		stat="$(git diff -w --ignore-blank-lines --numstat "$EFFECTIVE" "$HEAD_TREE" -- "$path" || true)"
	else
		stat="$(git diff -w --ignore-blank-lines --numstat "$EFFECTIVE" -- "$path" || true)"
	fi
	if [[ -n "$stat" && "$stat" != $'0\t0\t'* ]]; then
		trigger_set["$path"]=1
	fi
}

check_pair() {
	local path="$1" old="$2" new="$3"

	if [[ "$(basename "$path")" == "clippy.toml" ]] && is_text "$new"; then
		check_clippy_config "$path" "$new"
	fi

	if [[ "$path" == *.rs ]] && is_text "$new"; then
		flag_added "$path" "$old" "$new" \
			'#\[deprecated' \
			'new compatibility shim'
		flag_added "$path" "$old" "$new" \
			'#\[serde\([[:space:]]*alias' \
			'new serde alias'
		flag_added "$path" "$old" "$new" \
			'cfg!\([[:space:]]*(target_os|target_family|windows|unix)([^[:alnum:]_]|$)' \
			'platform API behind cfg!'

		pub_use_as_statements "$old" | sort >"${tmp}/pubuse.old"
		pub_use_as_statements "$new" | sort >"${tmp}/pubuse.new"
		local stmt
		while IFS= read -r stmt || [[ -n "${stmt:-}" ]]; do
			[[ -z "$stmt" ]] && continue
			report "${path}: new pub use alias: ${stmt:0:180}"
		done < <(added_lines "${tmp}/pubuse.old" "${tmp}/pubuse.new" || true) || true

		if [[ "$path" == crates/sqyre-app/* || "$path" == crates/sqyre-executor/* ]]; then
			flag_added "$path" "$old" "$new" \
				'sqyre_capture::(linux::|win::|android::)|portal_pipewire|win::capture([^[:alnum:]_]|$)' \
				'platform capture import'
		fi
		# Only the derives' generated code names support paths; the
		# domain defines Fields' in its lib.rs and the ui crate defines
		# View's in its lib.rs.
		if [[ "$path" == crates/next/* && "$path" != crates/next/sqyre-next-fields-derive/* &&
			"$path" != crates/next/sqyre-next-domain/src/lib.rs &&
			"$path" != crates/next/sqyre-next-ui/src/lib.rs ]]; then
			flag_added "$path" "$old" "$new" \
				'__private' \
				'derive support path outside generated code'
		fi
		if [[ "$path" == crates/sqyre-domain/* || "$path" == crates/sqyre-ports/* ]]; then
			flag_added "$path" "$old" "$new" \
				'sqyre_(app|capture|executor|overlay)(::|;|[[:space:]])' \
				'wrong-layer import'
		fi

		check_perf "$path" "$old" "$new"
	fi

	if [[ "$path" == "scripts/coverage-floors.json" ]]; then
		check_floors "$old" "$new"
	fi

	case "$path" in
	crates/sqyre-domain/Cargo.toml | crates/sqyre-ports/Cargo.toml)
		check_dep_edge "$path" "$old" "$new" sqyre-app sqyre-capture sqyre-executor sqyre-overlay
		;;
	crates/sqyre-app/Cargo.toml | crates/sqyre-executor/Cargo.toml)
		check_dep_edge "$path" "$old" "$new" sqyre-capture
		;;
	esac

	if [[ "$path" == docs/examples/*.md ]] && is_text "$new"; then
		if added_lines "$old" "$new" | grep -Eq 'Test:.*::'; then
			citation_added=1
		fi
	fi
}

check_clippy_config() {
	local path="$1" new="$2" parent_rel="" parent_tmp required
	case "$path" in
	clippy.toml) return ;;
	crates/next/clippy.toml) parent_rel="clippy.toml" ;;
	crates/next/*/clippy.toml) parent_rel="crates/next/clippy.toml" ;;
	crates/*/clippy.toml) parent_rel="clippy.toml" ;;
	*) return ;;
	esac

	parent_tmp="${tmp}/clippy-parent"
	: >"$parent_tmp"
	if [[ -n "$HEAD_TREE" ]]; then
		blob_to "$HEAD_TREE" "$parent_rel" "$parent_tmp"
	elif [[ -f "$parent_rel" ]]; then
		cat "$parent_rel" >"$parent_tmp"
	else
		blob_to "$EFFECTIVE" "$parent_rel" "$parent_tmp"
	fi

	ban_paths "$parent_tmp" >"${tmp}/clippy-parent-bans"
	ban_paths "$new" >"${tmp}/clippy-child-bans"
	while IFS= read -r required || [[ -n "${required:-}" ]]; do
		[[ -z "$required" ]] && continue
		if ! grep -Fxq "$required" "${tmp}/clippy-child-bans"; then
			report "${path}: clippy.toml lacks ban ${required} from ${parent_rel}"
		fi
	done <"${tmp}/clippy-parent-bans" || true
}

ban_paths() {
	sed -n 's/^[[:space:]]*{ path = "\([^"]*\)".*/\1/p' "$1"
}

check_dep_edge() {
	local path="$1" old="$2" new="$3" crate
	shift 3
	for crate in "$@"; do
		if dep_present "$new" "$crate" && ! dep_present "$old" "$crate"; then
			report "${path}: new dependency edge on ${crate}"
		fi
	done
}

check_floors() {
	local old="$1" new="$2" name old_floor path new_floor
	extract_floors "$old" >"${tmp}/floors.old"
	extract_floors "$new" >"${tmp}/floors.new"
	while IFS=$'\t' read -r name old_floor path || [[ -n "${name:-}" ]]; do
		[[ -z "$name" ]] && continue
		new_floor="$(awk -F '\t' -v n="$name" '$1 == n { print $2; exit }' "${tmp}/floors.new")"
		if [[ -z "$new_floor" ]]; then
			# Dropping a floor is allowed when its source file is gone with it.
			if floor_source_gone "$path"; then
				continue
			fi
			report "scripts/coverage-floors.json: removed floor ${name} (${old_floor})"
		elif awk -v o="$old_floor" -v n="$new_floor" 'BEGIN { exit !(n + 0 < o + 0) }'; then
			report "scripts/coverage-floors.json: floor ${name} decreased ${old_floor} -> ${new_floor}"
		fi
	done <"${tmp}/floors.old" || true
}

# True when `path` (a coverage-floors needle) matches no file in the tree.
# An empty path is not an excuse: the floor stays required.
floor_source_gone() {
	local needle="$1" file base
	[[ -n "$needle" ]] || return 1
	while IFS= read -r file; do
		[[ -n "$file" ]] || continue
		base="${file##*/}"
		if [[ "$needle" == /* ]]; then
			[[ "$file" == *"$needle"* ]] && return 1
		elif [[ "$needle" == */* ]]; then
			[[ "$file" == *"/$needle" ]] && return 1
		elif [[ "$base" == "$needle" ]]; then
			return 1
		fi
	done < <(find crates -type f -name '*.rs' -print 2>/dev/null || true)
	return 0
}

perf_calls() {
	grep -oE 'perf_budget_secs\([0-9]+([.][0-9]+)?\)' "$1" | sed -E 's/.*\(([0-9.]+)\)/\1/' || true
}

perf_multiplier() {
	grep -oE 'release_secs[[:space:]]*\*[[:space:]]*[0-9]+([.][0-9]+)?' "$1" | head -n 1 |
		grep -oE '[0-9]+([.][0-9]+)?$' || true
}

check_perf() {
	local path="$1" old="$2" new="$3"
	local -a old_arr=() new_arr=()
	local i=0 count=0 o n old_mul new_mul
	mapfile -t old_arr < <(perf_calls "$old")
	mapfile -t new_arr < <(perf_calls "$new")
	count=${#old_arr[@]}
	if ((${#new_arr[@]} < count)); then
		count=${#new_arr[@]}
	fi
	while ((i < count)); do
		o="${old_arr[$i]}"
		n="${new_arr[$i]}"
		if [[ -n "$o" && -n "$n" ]] && awk -v o="$o" -v n="$n" 'BEGIN { exit !(n + 0 > o + 0) }'; then
			report "${path}: perf_budget_secs loosened ${o} -> ${n}"
		fi
		i=$((i + 1))
	done || true
	old_mul="$(perf_multiplier "$old")"
	new_mul="$(perf_multiplier "$new")"
	if [[ -n "$old_mul" && -n "$new_mul" ]]; then
		if awk -v o="$old_mul" -v n="$new_mul" 'BEGIN { exit !(n + 0 > o + 0) }'; then
			report "${path}: perf_budget_secs debug multiplier loosened ${old_mul} -> ${new_mul}"
		fi
	fi
}

load_new() {
	local path="$1"
	if [[ -n "$HEAD_TREE" ]]; then
		blob_to "$HEAD_TREE" "$path" "$newblob"
	elif [[ -f "$path" ]]; then
		cat "$path" >"$newblob"
	else
		: >"$newblob"
	fi
}

consider() {
	local status="$1" oldpath="$2" newpath="$3" path
	path="${newpath:-$oldpath}"
	[[ -n "$path" ]] || return 0

	: >"$oldblob"
	: >"$newblob"
	if [[ -n "$oldpath" && "$status" != "??" ]]; then
		blob_to "$EFFECTIVE" "$oldpath" "$oldblob"
	fi
	if [[ -n "$newpath" ]]; then
		load_new "$newpath"
	fi
	if ! is_text "$oldblob" || ! is_text "$newblob"; then
		return 0
	fi
	check_pair "$path" "$oldblob" "$newblob"

	if [[ "$status" == "??" ]]; then
		if is_trigger "$newpath" && grep -q '[^[:space:]]' "$newblob"; then
			trigger_set["$newpath"]=1
		fi
		return 0
	fi
	if [[ -n "$oldpath" ]]; then
		note_trigger "$oldpath"
	fi
	if [[ -n "$newpath" && "$newpath" != "$oldpath" ]]; then
		note_trigger "$newpath"
	fi
}

while IFS= read -r -d '' status; do
	if [[ "$status" == R* || "$status" == C* ]]; then
		IFS= read -r -d '' oldpath
		IFS= read -r -d '' newpath
		consider "$status" "$oldpath" "$newpath"
	else
		IFS= read -r -d '' path
		if [[ "$status" == D* ]]; then
			consider "$status" "$path" ""
		else
			consider "$status" "$path" "$path"
		fi
	fi
done < <(
	if [[ -n "$HEAD_TREE" ]]; then
		git diff -z --name-status -M "$EFFECTIVE" "$HEAD_TREE"
	else
		git diff -z --name-status -M "$EFFECTIVE"
	fi
) || true

if [[ -z "$HEAD_TREE" ]]; then
	while IFS= read -r -d '' path; do
		consider "??" "" "$path"
	done < <(git ls-files -z --others --exclude-standard) || true
fi

if ((${#trigger_set[@]} > 0)) && ((citation_added == 0)); then
	files="$(printf '%s\n' "${!trigger_set[@]}" | sort | head -n 8 | paste -sd ', ' -)"
	report "UI or search change without a new docs/examples Test: citation (${files})"
fi

if ((${#reports[@]})); then
	printf '%s\n' "${reports[@]}"
	exit 1
fi
echo "diff-quality: pass"
