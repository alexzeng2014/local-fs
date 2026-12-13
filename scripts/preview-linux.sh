#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Linux ]] || { echo 'Run this preview inside Linux.' >&2; exit 1; }
cargo build --release --locked
export LOCAL_FS_HOME="${LOCAL_FS_HOME:-$(mktemp -d "${TMPDIR:-/tmp}/local-fs-linux-preview.XXXXXX")}"
printf 'Preview library: %s\n' "$LOCAL_FS_HOME"
exec "${CARGO_TARGET_DIR:-target}/release/local-fs"
