#!/usr/bin/env bash
# `make android-image`: build the local Android image, sqyre-dev-android, from the
# `android` stage of .devcontainer/Dockerfile (base + SDK/NDK/emulator/scrcpy).
#
# The image is labelled with the hash of the Dockerfile it came from. A matching
# image is left alone; any other is rebuilt, so it never falls behind the
# toolchain and tools the devcontainers get from the same file.
set -euo pipefail
_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib/repo-root.sh
. "$_here/../lib/repo-root.sh"

IMAGE=sqyre-dev-android
LABEL=sqyre.dockerfile-sha256
dockerfile="$REPO_ROOT/.devcontainer/Dockerfile"

want="$(sha256sum "$dockerfile" | cut -d' ' -f1)"
have="$(docker image inspect -f "{{index .Config.Labels \"$LABEL\"}}" "$IMAGE" 2>/dev/null || true)"
if [ "$have" = "$want" ]; then
	echo "$IMAGE is up to date"
	exit 0
fi
echo "Building $IMAGE from .devcontainer/Dockerfile"
# Context is .devcontainer (not the whole repo) — the Dockerfile has no COPY.
docker build --target android --label "$LABEL=$want" -f "$dockerfile" -t "$IMAGE" \
	"$REPO_ROOT/.devcontainer"
