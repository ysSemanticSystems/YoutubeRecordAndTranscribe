# DesktopMax Integration Brief

Copy everything below the line into DesktopMax (code/cowork mode recommended for implementation).

---

## PROMPT START — paste below into DesktopMax

You are implementing a **generalized External Knowledge Source (EKS)** system in DesktopMax — a clean, navigable pattern for wiring companion services that ingest domain data locally and expose retrieval over HTTP, while **DesktopMax + LM Studio** handles all LLM generation.

This is not a one-off hack. The first concrete integration is **YoutubeRecordAndTranscribe (YRT)**, a separate Rust service at `http://127.0.0.1:8787`. Design the abstraction so future companions (wikis, local corpora, other vector DBs) plug in the same way.

### Context: what YRT is today

YRT is a standalone Rust workspace (NOT part of DesktopMax) that:
- Manages **projects** (e.g. "Hearthstone Battlegrounds") with YouTube channels, batch jobs, transcriptions
- Transcribes locally with Whisper large-v3-turbo (never YouTube CC)
- Stores vectors in Docker Qdrant container `YoutubeRecordings` on host port **16333** (not 6333)
- Exposes HTTP API on **8787** with a React management UI

**Existing YRT endpoints relevant to you:**
```
GET  /api/health
GET  /api/projects
GET  /api/projects/{id}/stats
GET  /api/search?project_id={uuid}&q={query}&limit={n}
GET  /api/videos/{id}/transcription
GET  /api/ws   (job progress WebSocket)
```

Search returns `SearchResult[]`:
```json
{
  "score": 0.87,
  "chunk": {
    "id": "...",
    "title": "...",
    "content": "...",
    "source_kind": "transcription" | "wiki",
    "metadata": { "video_id": "...", "model": "...", "path": "...", "patch": "..." }
  }
}
```

YRT does **not** call any LLM. Retrieval only. LM Studio (already configured in DesktopMax via `[lmstudio]` / `OpenAiCompatibleProvider`) is the sole inference endpoint.

### Context: DesktopMax architecture constraints

Read before coding:
- `AGENTS.md` — workspace rules, memory on port **15433**, core must not depend on memory
- `crates/core/src/provider/openai_compat.rs` — LM Studio is text-only today (no tool_calls to API)
- `crates/memory/src/runtime.rs` — **best pattern to mirror**: `prepare_turn()` retrieves context, injects into session before LLM call
- `crates/core/src/skills.rs` + `skills/manifest.toml` — slash-command skills
- `crates/core/src/agent.rs` — `execute_tool()` for code/cowork tools (Anthropic path has tools; LM Studio path does not send them)
- `config.example.toml` — config shape

**Critical constraint:** Because LM Studio is text-only, the primary integration path for chat mode must be **prompt injection** (like memory), not agent tool loops. Skills can optionally pre-fetch for explicit `/command` flows.

**Do not:**
- Merge YRT into DesktopMax monorepo
- Add Ollama or a second LLM config for companions
- Unify Qdrant (16333) with memory Postgres (15433) — different data, different lifecycles
- Use port 6333 for anything

---

## Your task: design + implement External Knowledge Sources

### 1. Abstraction layer (new crate or module)

Create a reusable pattern, e.g. `crates/knowledge/` or `crates/core/src/knowledge/`, with:

```rust
// Conceptual — refine names to match DesktopMax conventions
trait KnowledgeSource: Send + Sync {
    fn id(&self) -> &str;
    fn display_name(&self) -> &str;
    async fn health(&self) -> Result<SourceHealth>;
    async fn list_scopes(&self) -> Result<Vec<KnowledgeScope>>;  // e.g. YRT "projects"
    async fn retrieve(&self, request: RetrieveRequest) -> Result<RetrieveResponse>;
}

struct RetrieveRequest {
    query: String,
    scope_id: Option<String>,   // e.g. project UUID
    limit: usize,
    source_kinds: Option<Vec<String>>,  // filter: transcription, wiki, etc.
}

struct RetrieveResponse {
    chunks: Vec<KnowledgeChunk>,
    prompt_block: String,         // pre-formatted for system prompt injection
    citations: Vec<Citation>,     // structured for UI
}

struct Citation {
    source_id: String,
    title: String,
    source_kind: String,
    excerpt: String,
    score: f32,
    links: Vec<CitationLink>,     // e.g. youtube timestamp, wiki path
}
```

Implement **`YrtKnowledgeSource`** as the first adapter:
- Config: `base_url` default `http://127.0.0.1:8787`
- `list_scopes` → `GET /api/projects`
- `retrieve` → `GET /api/search?...`
- Map YRT `SearchResult` → `KnowledgeChunk` + `Citation`
- Build `prompt_block` as XML or markdown, e.g. `<external_knowledge source="yrt" project="...">...</external_knowledge>`

Registry: `KnowledgeRegistry` loads enabled sources from config.

### 2. Config (`config.example.toml`)

```toml
[knowledge]
enabled = true
inject_into_prompt = true
max_chunks_per_source = 8
max_total_prompt_chars = 12000
auto_retrieve = true          # retrieve on every turn when sources enabled
show_citations_in_ui = true

[[knowledge.sources]]
id = "youtube-recordings"
type = "yrt"
enabled = true
display_name = "YouTube Recordings"
base_url = "http://127.0.0.1:8787"
default_scope_id = ""         # optional default project UUID
health_check_on_startup = true
```

Support env overrides: `DESKTOPMAX_YRT_URL`, `DESKTOPMAX_YRT_PROJECT`.

### 3. Runtime integration (mirror memory)

Wire in **CLI first** (same as memory — core stays independent):

```rust
pub struct KnowledgeRuntime {
    registry: KnowledgeRegistry,
    settings: KnowledgeSettings,
    active_sources: Vec<String>,   // per-session or per-conversation
    active_scopes: HashMap<String, String>,  // source_id -> scope_id
}

impl KnowledgeRuntime {
    pub async fn prepare_turn(&self, session: &mut Session, user_input: &str) -> Result<()>;
    pub fn format_for_injection(&self, responses: &[RetrieveResponse]) -> String;
}
```

Hook into the same call site as `MemoryRuntime::prepare_turn()` in CLI.
Injection order in system prompt (document clearly):
1. Base system prompt (mode)
2. `<user_memory>` (if enabled)
3. `<external_knowledge>` (if enabled)
4. Environment context

For **Tauri app** (`crates/app/`): add minimal integration or document as CLI-only phase 1 with UI reading the same config.

### 4. Skills (explicit commands)

Add to `skills/manifest.toml`:

```toml
[[skills]]
id = "youtube-knowledge"
name = "YouTube Knowledge"
description = "Query transcribed YouTube commentary and imported wiki data via YoutubeRecordAndTranscribe"
path = "knowledge/youtube-knowledge.md"
user_invocable = true
slash_command = "/yt"
```

Skill behavior:
- `/yt` alone → list YRT projects (scopes), show active project
- `/yt project <uuid|name>` → set active scope for session
- `/yt <question>` → force retrieve + answer with citations
- Document that background auto-retrieve also runs when `[knowledge] auto_retrieve = true`

### 5. UI — clean navigation (Tauri `crates/app/ui/`)

Add a **Knowledge** section to the interface. Requirements:

**Sidebar or settings panel — "Knowledge Sources"**
- List configured sources with health dot (green/yellow/red from `/api/health`)
- Per source: enable toggle, scope picker (dropdown of projects for YRT)
- Link: "Manage pipeline →" opens `http://127.0.0.1:8787` in system browser (YRT has its own job UI)
- Status line when source unreachable: actionable message ("Start YRT: `cd ... && ./scripts/run.sh`")

**Chat UI — citations**
- When a turn used external knowledge, show collapsible **Sources** chip below the assistant message
- Each citation: title, kind badge (transcription/wiki), score, excerpt
- Click transcription citation → open `https://youtube.com/watch?v={id}&t={seconds}` when metadata allows
- Click wiki citation → show path/patch from metadata

**Session indicator**
- Subtle header badge: `📚 Hearthstone Battlegrounds` when scope active
- Click to change scope without leaving chat

Keep UI minimal — do NOT rebuild YRT's project management inside DesktopMax. DesktopMax = chat + source selection + citations. YRT = ingest/transcribe/admin.

### 6. Provider behavior with LM Studio

- Do NOT send tool definitions to LM Studio for knowledge retrieval
- Retrieval happens **before** `provider.stream()` / `provider.complete()`
- Injected context must instruct model: "Answer using provided external knowledge. Cite sources by title and kind. Say when evidence is insufficient."
- If retrieval returns empty, inject nothing (or a one-liner: no relevant knowledge found)

### 7. Tests

- Unit test: YRT JSON → `RetrieveResponse` mapping (fixture file)
- Unit test: `prompt_block` formatting, char limit truncation
- Integration test (optional, `#[ignore]`): hits live YRT if `YRT_INTEGRATION=1`

### 8. Documentation

- `docs/KNOWLEDGE.md` — architecture, config, adding new source types
- Update `README.md` with Knowledge Sources section
- Update `AGENTS.md` with knowledge system rules (ports, no LLM in companions)

---

## Deliverables checklist

- [ ] `KnowledgeSource` trait + `YrtKnowledgeSource` adapter
- [ ] `[knowledge]` config section + env overrides
- [ ] `KnowledgeRuntime::prepare_turn()` wired in CLI
- [ ] `/yt` skill + skill markdown
- [ ] Tauri UI: source list, health, scope picker, citation display
- [ ] `docs/KNOWLEDGE.md`
- [ ] Tests for mapping and prompt formatting
- [ ] No new LLM provider; LM Studio unchanged

---

## FINAL SECTION — generate handoff prompt for YRT

After you complete the design (whether or not all code is finished), output a separate markdown section titled:

```
# HANDOFF PROMPT FOR YOUTUBERECORDANDTRANSCRIBE
```

This section is a **complete, copy-paste prompt** intended for the YoutubeRecordAndTranscribe repository agent. It must document exactly what you built/planned so YRT can adapt its API and UI to match. Include:

1. **Contract summary** — every HTTP endpoint DesktopMax calls or needs, with exact request/response JSON schemas
2. **New endpoints YRT should add** — e.g. `POST /api/retrieve` with structured `citations[]`, `prompt_block`, scope listing improvements, health fields DesktopMax expects
3. **Citation schema** — fields DesktopMax needs in metadata (video_id, start_ms, youtube_url, wiki_path, patch_tag, project_name)
4. **Authentication** — if you assumed localhost-only or added API keys, state it
5. **UI deep links** — URLs DesktopMax will open for pipeline management, per-video transcript view, search with pre-filled query
6. **WebSocket events** — if DesktopMax UI subscribes to YRT job progress, document event shapes expected
7. **Config reciprocity** — what YRT should document in its README for DesktopMax users (`DESKTOPMAX_YRT_URL`, default project, etc.)
8. **Breaking changes** — anything YRT must change from its current `/api/search` shape
9. **Example flows** — 2–3 end-to-end examples (e.g. "User asks about patch 32.2 beast comp in DesktopMax chat")
10. **Open questions** — decisions you deferred that YRT should weigh in on

Write the handoff prompt in imperative tone ("Implement X in YRT…") with concrete file/route suggestions for the YRT repo structure (`crates/yrt-server/src/api.rs`, etc.).

Do not summarize vaguely. The handoff prompt must be actionable without reading DesktopMax source.

## PROMPT END
