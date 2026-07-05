# YoutubeRecordAndTranscribe

Local-first pipeline for transcribing YouTube channel audio, indexing content in a vector database, and cross-referencing imported reference datasets. Processing runs on your machine; transcription uses local speech recognition rather than platform-provided captions.

## Overview

YoutubeRecordAndTranscribe (YRT) organizes work into **projects**. Each project can track YouTube channels, run batch ingestion jobs, store transcriptions, and import supplementary markdown corpora (for example game wikis or patch notes) for semantic search alongside video commentary.

The stack is **Rust-centric** with a React management UI, SQLite for metadata, Qdrant for embeddings, and Whisper large-v3-turbo (via whisper.cpp) for on-device transcription.

## Features

- **Multi-project workspace** — isolate channels, videos, and datasets per topic or use case
- **YouTube channel tracking** — discover and track video IDs with per-video status
- **Batch jobs** — sync channels, transcribe batches, import or remove wiki datasets, reindex vectors
- **Local ASR** — Whisper large-v3-turbo via whisper.cpp (Metal on Apple Silicon)
- **Vector search** — Qdrant in Docker (`YoutubeRecordings`) with local embeddings
- **Wiki import** — markdown datasets with optional patch/version folder conventions
- **Web dashboard** — project management, job progress (WebSocket), transcript viewer, semantic search
- **Test coverage** — unit tests across domain, persistence, ingestion, and API layers

## Quick start

```bash
chmod +x scripts/*.sh
./scripts/setup.sh
./scripts/run.sh
```

Open http://127.0.0.1:8787

### Example workflow

1. Create a project (for example, a game meta-analysis collection).
2. Add YouTube channels (URL, display name, channel ID).
3. Run **Sync channels** to discover video IDs.
4. Run **Transcribe batch** to download audio, transcribe locally, and embed into Qdrant.
5. Place reference markdown in `~/.yrt/imports/<project-uuid>/` (optional patch subfolders, e.g. `patch-32.2/`).
6. Run **Import wiki**.
7. Use **Cross-reference search** to query commentary and reference material together.

## Architecture

```
┌─────────────┐     ┌──────────────┐     ┌─────────────────────┐
│  React UI   │────▶│  yrt-server  │────▶│  SQLite (~/.yrt)    │
│  (Vite)     │ WS  │  (Axum)      │     │  projects/videos/   │
└─────────────┘     └──────┬───────┘     │  jobs/transcripts   │
                           │             └─────────────────────┘
                           ▼
                    ┌──────────────┐     ┌─────────────────────┐
                    │  yrt-jobs    │────▶│  yt-dlp (audio only)│
                    │  batch runner│     │  subtitles disabled │
                    └──────┬───────┘     └─────────────────────┘
                           │
              ┌────────────┼────────────┐
              ▼            ▼            ▼
     ┌────────────┐ ┌───────────┐ ┌──────────────┐
     │ whisper.cpp│ │ fastembed │ │ Qdrant Docker│
     │ large-v3-  │ │ embeddings│ │ YoutubeRecs  │
     │ turbo      │ │           │ │ :16333       │
     └────────────┘ └───────────┘ └──────────────┘
```

## Development

```bash
# Vector database
docker compose -f docker/compose.yml up -d

# API server
cargo run -p yrt-server

# UI dev server (proxies /api)
cd frontend && npm install && npm run dev
```

### Tests

```bash
cargo test --workspace
```

## Environment

| Variable | Default | Description |
|----------|---------|-------------|
| `YRT_DATA_DIR` | `~/.yrt` | Database, models, audio cache, wiki imports |
| `YRT_BIND` | `127.0.0.1:8787` | Server listen address |
| `YRT_QDRANT_URL` | `http://127.0.0.1:16333` | Qdrant HTTP API |
| `YRT_YT_DLP` | auto-detect | Path to yt-dlp binary |
| `YRT_FRONTEND_DIST` | `frontend/dist` | Built UI static files |

## Transcription policy

This project does not use YouTube creator captions or auto-generated subtitles. Audio is downloaded via yt-dlp with subtitle extraction disabled, then transcribed locally with Whisper large-v3-turbo.

## Companion integrations

YRT exposes an HTTP retrieval API suitable for external chat clients. See [`docs/desktopmax-integration-brief.md`](docs/desktopmax-integration-brief.md) for integration with DesktopMax and similar tools that handle LLM inference separately.

## Related projects

Local processing patterns draw on approaches used by [meetily](https://github.com/Zackriya-Solutions/meetily) (on-device transcription and privacy-oriented design).

## License

MIT — see [LICENSE](LICENSE).
