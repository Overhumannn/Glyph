#!/usr/bin/env bash
# Run with CAP_SYS_ADMIN, on a disposable Linux runner or inside a private mount namespace.
set -euo pipefail
exe=$(realpath "$1")
stage=$(mktemp -d)
trap 'rmdir "$stage"' EXIT
unshare --mount --propagation private bash -c '
  set -e
  mount -t tmpfs -o size=4M tmpfs "$1"
  "$2" "$1"
' bash "$stage" "$exe"
