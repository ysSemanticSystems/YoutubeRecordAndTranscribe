#!/usr/bin/env bash
set -euo pipefail

DATA_DIR="${YRT_DATA_DIR:-$HOME/.yrt}"
MODELS_DIR="$DATA_DIR/models"
MODEL_FILE="$MODELS_DIR/ggml-large-v3-turbo.bin"

mkdir -p "$MODELS_DIR"

# Primary mirror: Hugging Face ggml converted weights used by whisper.cpp
URL="${YRT_WHISPER_MODEL_URL:-https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin}"

echo "Downloading Whisper large-v3-turbo to $MODEL_FILE"
curl -fL --progress-bar "$URL" -o "$MODEL_FILE"
echo "Done: $(du -h "$MODEL_FILE" | awk '{print $1}')"
