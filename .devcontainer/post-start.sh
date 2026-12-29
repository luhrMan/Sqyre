#!/usr/bin/env bash
# Cheap per-attach fixes for bind-mount UID / ownership drift across hosts.
# Avoid recursive chown of the whole tree — only fix known writable caches.
set -euo pipefail

# Git refuses worktrees when the bind-mount owner UID ≠ the container user
# (common when updateRemoteUserUID remaps late, or host UID ≠ image UID).
if command -v git >/dev/null 2>&1; then
  if ! git config --global --get-all safe.directory 2>/dev/null | grep -qx '\*'; then
    git config --global --add safe.directory '*'
  fi
fi

fix_writable() {
  local p="$1"
  [ -e "$p" ] || return 0
  [ -w "$p" ] && return 0
  sudo chown -R "$(id -u):$(id -g)" "$p" 2>/dev/null || true
}

fix_writable "${CARGO_HOME:-/home/vscode/.cargo}"
fix_writable "${RUSTUP_HOME:-/usr/local/rustup}"
fix_writable "${SCCACHE_DIR:-/sccache}"
fix_writable /workspace/target
fix_writable /workspace/.cache
fix_writable /workspace/bin
fix_writable /workspace/.cargo-home

# Direct `cargo` should hit this checkout's target/, not the editor sandbox tree.
install_cargo_wrapper() {
  local src="/workspace/.devcontainer/bin/cargo"
  local dest_dir="${CARGO_HOME:-/home/vscode/.cargo}/bin"
  [ -f "$src" ] || return 0
  mkdir -p "$dest_dir"
  ln -sfn "$src" "$dest_dir/cargo"
  local line='case ":$PATH:" in *:"$HOME/.cargo/bin":*) ;; *) export PATH="$HOME/.cargo/bin:$PATH" ;; esac'
  local file
  for file in "$HOME/.bashrc" "$HOME/.profile"; do
    [ -f "$file" ] || continue
    grep -Fqx "$line" "$file" || printf '\n%s\n' "$line" >> "$file"
  done
}
install_cargo_wrapper
