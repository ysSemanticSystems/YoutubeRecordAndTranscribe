#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${YRT_DATA_DIR:-$HOME/.yrt}"
MODELS_DIR="$DATA_DIR/models"
BIN_DIR="$DATA_DIR/bin"

echo "==> YoutubeRecordAndTranscribe first-run setup"
echo "    Data directory: $DATA_DIR"

mkdir -p "$MODELS_DIR" "$BIN_DIR" "$DATA_DIR/audio" "$DATA_DIR/imports"

# --- Docker: YoutubeRecordings vector database ---
if ! command -v docker >/dev/null 2>&1; then
  echo "ERROR: Docker is required. Install Docker Desktop and re-run." >&2
  exit 1
fi

echo "==> Starting YoutubeRecordings (Qdrant) via Docker Compose"
docker compose -f "$ROOT/docker/compose.yml" up -d

echo "==> Waiting for Qdrant health"
for i in {1..30}; do
  if curl -fsS "http://127.0.0.1:16333/healthz" >/dev/null 2>&1; then
    echo "    Qdrant is healthy"
    break
  fi
  sleep 1
  if [[ $i -eq 30 ]]; then
    echo "ERROR: Qdrant did not become healthy in time" >&2
    exit 1
  fi
done

# --- yt-dlp (audio download, no CC subtitles) ---
if ! command -v yt-dlp >/dev/null 2>&1; then
  echo "==> Installing yt-dlp to $BIN_DIR"
  curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp" -o "$BIN_DIR/yt-dlp"
  chmod +x "$BIN_DIR/yt-dlp"
  export PATH="$BIN_DIR:$PATH"
else
  echo "==> yt-dlp already installed: $(command -v yt-dlp)"
fi

# --- ffmpeg ---
if ! command -v ffmpeg >/dev/null 2>&1; then
  echo "WARN: ffmpeg not found. Install with: brew install ffmpeg" >&2
else
  echo "==> ffmpeg found: $(command -v ffmpeg)"
fi

# --- whisper.cpp CLI (Metal build for Apple Silicon) ---
WHISPER_CLI="$BIN_DIR/whisper-cli"
if [[ ! -x "$WHISPER_CLI" ]]; then
  echo "==> Downloading whisper.cpp CLI (macOS arm64)"
  WHISPER_URL="${YRT_WHISPER_CLI_URL:-https://github.com/ggerganov/whisper.cpp/releases/download/v1.7.4/whisper-blas-bin-apple-darwin-arm64.zip}"
  TMP_ZIP="$(mktemp -t whisper.XXXXXX.zip)"
  curl -fsSL "$WHISPER_URL" -o "$TMP_ZIP"
  unzip -qo "$TMP_ZIP" -d "$BIN_DIR/whisper-unpack"
  find "$BIN_DIR/whisper-unpack" -name "whisper-cli" -exec mv {} "$WHISPER_CLI" \;
  chmod +x "$WHISPER_CLI"
  rm -rf "$BIN_DIR/whisper-unpack" "$TMP_ZIP"
else
  echo "==> whisper-cli already present: $WHISPER_CLI"
fi

MODEL_FILE="$MODELS_DIR/ggml-large-v3-turbo.bin"
if [[ ! -f "$MODEL_FILE" ]]; then
  echo "==> Downloading Whisper large-v3-turbo (~1.5 GB). This is the recommended July 2026 local ASR model."
  "$ROOT/scripts/download-model.sh"
else
  echo "==> Whisper model already present: $MODEL_FILE"
fi

# --- Frontend ---
if [[ -d "$ROOT/frontend" ]]; then
  echo "==> Building frontend"
  (cd "$ROOT/frontend" && npm install && npm run build)
fi

# --- Rust server ---
echo "==> Building Rust server (release)"
(cd "$ROOT" && cargo build --release -p yrt-server)

cat <<EOF

Setup complete.

Start the app:
  export YRT_DATA_DIR="$DATA_DIR"
  export YRT_YT_DLP="${BIN_DIR}/yt-dlp"
  export PATH="$BIN_DIR:\$PATH"
  "$ROOT/target/release/yrt-server"

Open: http://127.0.0.1:8787

Example project workflow:
  1. Create a project (e.g. "Hearthstone Battlegrounds")
  2. Add YouTube channels with commentary you trust
  3. Run "Sync channels" then "Transcribe batch"
  4. Import wiki markdown into: $DATA_DIR/imports/<project-uuid>/
  5. Run "Import wiki" to embed card/meta knowledge for cross-reference search

Vector DB: Docker container "YoutubeRecordings" on http://127.0.0.1:16333
Transcription: local Whisper large-v3-turbo (never YouTube CC)
EOF
