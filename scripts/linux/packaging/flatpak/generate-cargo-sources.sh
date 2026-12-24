#!/usr/bin/env bash
# Write cargo-sources.json, the crates flatpak-builder downloads before its offline
# build, from Cargo.lock. build-flatpak.sh runs this for every build, so the file is
# not committed. No network needed.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib/repo-root.sh
. "$SCRIPT_DIR/../../../lib/repo-root.sh"

python3 - "$REPO_ROOT/Cargo.lock" "$SCRIPT_DIR/cargo-sources.json" <<'PY'
import json
import sys
import tomllib

lock_path, out_path = sys.argv[1:]
CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index'
CONFIG = '''[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
'''

with open(lock_path, 'rb') as lock:
    packages = tomllib.load(lock)['package']

sources = []
for package in packages:
    name, version, source = package['name'], package['version'], package.get('source')
    if source is None:  # a workspace crate
        continue
    if source != CRATES_IO:
        sys.exit(f'{name} {version} comes from {source}: the Flatpak only gets crates.io crates')
    checksum, dest = package['checksum'], f'cargo/vendor/{name}-{version}'
    sources.append({
        'type': 'archive',
        'archive-type': 'tar-gzip',
        'url': f'https://static.crates.io/crates/{name}/{name}-{version}.crate',
        'sha256': checksum,
        'dest': dest,
    })
    sources.append({
        'type': 'inline',
        'contents': json.dumps({'package': checksum, 'files': {}}),
        'dest': dest,
        'dest-filename': '.cargo-checksum.json',
    })
sources.append({
    'type': 'inline',
    'contents': CONFIG,
    'dest': 'cargo',
    'dest-filename': 'config.toml',
})

with open(out_path, 'w', encoding='utf-8') as out:
    json.dump(sources, out, indent=4)
print(f'cargo-sources.json: {len(sources) // 2} crates from Cargo.lock')
PY
