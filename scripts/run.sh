#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export YRT_DATA_DIR="${YRT_DATA_DIR:-$HOME/.yrt}"
export YRT_FRONTEND_DIST="$ROOT/frontend/dist"
export PATH="${YRT_DATA_DIR}/bin:${PATH}"

if [[ -f "${YRT_DATA_DIR}/bin/yt-dlp" ]]; then
  export YRT_YT_DLP="${YRT_DATA_DIR}/bin/yt-dlp"
fi

exec "$ROOT/target/release/yrt-server"
