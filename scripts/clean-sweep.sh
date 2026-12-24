#!/usr/bin/env bash
# `make clean-sweep`: delete superseded builds of the workspace's own crates.
#
# Cargo rebuilds an edited crate in place, but starts another copy of every sqyre-*
# crate whenever a dependency's version or features change, and never deletes the
# old one. Of each unit (same crate, target, features, profile and flags) this keeps
# the current copy, the one before it, and whatever those were built against. How
# old a copy is does not matter, only that two newer ones replaced it. A deleted
# copy's incremental cache goes with it. Dependencies are left alone.
#
# Usage: clean-sweep.sh [--dry-run] <target-dir>...
set -euo pipefail

dry_run=
if [[ "${1:-}" == --dry-run ]]; then
	dry_run=1
	shift
fi

# Every file the choice needs, newest first: kind, mtime, hash, path. Cargo stores a
# unit's hash as little-endian hex but names it in decimal in the units that depend
# on it; a build that failed or is still running has none yet, printed as "-".
build_files() {
	local mtime path hex hash
	find "$1" \( -path '*/incremental/*' -prune -name '*-*' -o \
		-path '*/build/*/fingerprint/*.json' -o \
		-path '*/build/sqyre*/fingerprint/invoked.timestamp' -o \
		-path '*/build/sqyre*/out/*.d' \) -printf '%T@ %p\n' | sort -rn |
		while read -r mtime path; do
			hash=-
			case "$path" in
			*/invoked.timestamp) kind=started ;;
			*.d) kind=depinfo ;;
			*.json)
				kind=fingerprint
				hex=
				[[ ! -s "${path%.json}" ]] || hex="$(<"${path%.json}")"
				[[ -z "$hex" ]] || printf -v hash '%u' \
					"0x${hex:14:2}${hex:12:2}${hex:10:2}${hex:8:2}${hex:6:2}${hex:4:2}${hex:2:2}${hex:0:2}"
				;;
			*) kind=incremental ;;
			esac
			printf '%s %s %s %s\n' "$kind" "$mtime" "$hash" "$path"
		done
}

superseded_builds() {
	build_files "$1" | awk '
		function parent(path) { sub(/\/[^\/]*$/, "", path); return path }
		function base(path) { sub(/.*\//, "", path); return path }
		function keep(unit) {
			if (unit in kept) return
			kept[unit]
			queue[++queued] = unit
		}
		{
			kind = $1; mtime = $2; hash = $3; path = $0
			sub(/^[^ ]+ [^ ]+ [^ ]+ /, "", path)
			unit = parent(parent(path))
		}
		kind == "started" { started[unit] = mtime; compiled[++n_compiled] = unit; next }
		kind == "incremental" {
			name = base(path); sub(/-[^-]*$/, "", name)
			name = parent(parent(path)) SUBSEP name
			caches[name] = caches[name] path "\n"
			modified[path] = mtime
			next
		}
		kind == "depinfo" {
			name = base(path)
			if (!sub(/-[0-9a-f]+\.d$/, "", name)) next
			gsub(/-/, "_", name)
			crate_name[unit] = parent(parent(parent(unit))) SUBSEP name
			next
		}
		{
			getline id < path
			close(path)
			profile_dir = parent(parent(unit))
			units_of[profile_dir, hash] = units_of[profile_dir, hash] unit "\n"
			deps = id
			while (match(deps, /,[0-9]+\]/)) {
				deps_of[unit] = deps_of[unit] substr(deps, RSTART + 1, RLENGTH - 2) " "
				deps = substr(deps, RSTART + RLENGTH)
			}
			if (path !~ /\/build\/sqyre[^\/]*\/[^\/]*\/fingerprint\/[^\/]*$/) next
			sub(/"rustc":[0-9]+,/, "", id)
			sub(/"deps":.*,"rustflags"/, "\"rustflags\"", id)
			ours[++n_ours] = unit
			key[n_ours] = parent(unit) SUBSEP base(path) SUBSEP id
			written[n_ours] = mtime
		}
		END {
			# The two copies of each unit that were compiled last.
			for (i = 1; i <= n_ours; i++) {
				unit = ours[i]; k = key[i]
				if (!(unit in started)) started[unit] = written[i]
				t = started[unit] + 0
				if (!(k in current) || t > started[current[k]] + 0) {
					if (k in current) previous[k] = current[k]
					current[k] = unit
				} else if (!(k in previous) || t > started[previous[k]] + 0) previous[k] = unit
			}
			for (k in current) keep(current[k])
			for (k in previous) keep(previous[k])
			for (i = 1; i <= queued; i++) {
				n = split(deps_of[queue[i]], dep, " ")
				for (d = 1; d <= n; d++) {
					m = split(units_of[parent(parent(queue[i])), dep[d]], found, "\n")
					for (u = 1; u < m; u++) keep(found[u])
				}
			}
			for (i = 1; i <= n_ours; i++) {
				unit = ours[i]
				if (unit in kept || unit in dropped) continue
				dropped[unit]
				print unit
			}

			# rustc names a cache after the crate only. Each copy has its own, written
			# as it compiles, so pair them off by time, newest first.
			for (i = 1; i <= n_compiled; i++) {
				unit = compiled[i]
				if (!(unit in crate_name)) continue
				n = split(caches[crate_name[unit]], cache, "\n")
				best = ""
				for (c = 1; c < n; c++) {
					if (cache[c] in owned) continue
					gap = modified[cache[c]] - started[unit]
					if (gap < 0) gap = -gap
					if (best == "" || gap < best_gap) { best = cache[c]; best_gap = gap }
				}
				if (best == "") continue
				owned[best]
				if (!(unit in dropped)) in_use[best]
			}
			for (path in modified) if (!(path in in_use)) print path
		}'
}

for target in "$@"; do
	[[ -d "$target" ]] || continue
	mapfile -t old < <(superseded_builds "$target")
	((${#old[@]})) || continue
	if [[ -n "$dry_run" ]]; then
		printf '%s\n' "${old[@]}"
	else
		printf '%s\0' "${old[@]}" | xargs -0 rm -rf --
		echo "$target: removed ${#old[@]} superseded builds, now $(du -sh "$target" | cut -f1)"
	fi
done
