import { useCallback, useEffect, useMemo, useState } from "react";
import { Link, useParams } from "react-router-dom";
import {
  BookOpen,
  ChevronLeft,
  Download,
  Layers,
  Play,
  RefreshCw,
  Search,
  Trash2,
  Youtube,
} from "lucide-react";
import {
  api,
  connectJobSocket,
  type Channel,
  type Job,
  type Project,
  type ProjectStats,
  type SearchResult,
  type Transcription,
  type Video,
  type WikiDataset,
} from "../api";
import { Badge, Button, Card, ProgressBar, StatTile } from "../components/ui";

const statusTone: Record<string, "neutral" | "success" | "warn" | "accent"> = {
  complete: "success",
  failed: "warn",
  transcribing: "accent",
  downloading: "accent",
  embedding: "accent",
  discovered: "neutral",
  queued: "neutral",
  skipped: "neutral",
};

export function ProjectPage() {
  const { id = "" } = useParams();
  const [project, setProject] = useState<Project | null>(null);
  const [stats, setStats] = useState<ProjectStats | null>(null);
  const [channels, setChannels] = useState<Channel[]>([]);
  const [videos, setVideos] = useState<Video[]>([]);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [wiki, setWiki] = useState<WikiDataset[]>([]);
  const [selectedVideo, setSelectedVideo] = useState<Video | null>(null);
  const [transcription, setTranscription] = useState<Transcription | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<SearchResult[]>([]);
  const [channelForm, setChannelForm] = useState({
    youtube_channel_id: "",
    display_name: "",
    channel_url: "",
  });
  const [busy, setBusy] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!id) return;
    const [p, s, c, v, j, w] = await Promise.all([
      api.listProjects().then((all) => all.find((x) => x.id === id) ?? null),
      api.projectStats(id),
      api.listChannels(id),
      api.listVideos(id),
      api.listJobs(id),
      api.listWiki(id),
    ]);
    setProject(p);
    setStats(s);
    setChannels(c);
    setVideos(v);
    setJobs(j);
    setWiki(w);
  }, [id]);

  useEffect(() => {
    refresh().catch(console.error);
  }, [refresh]);

  useEffect(() => {
    const ws = connectJobSocket((event) => {
      const e = event as { type?: string; job?: Job };
      if (e.type === "job_updated" && e.job?.project_id === id) {
        setJobs((prev) => {
          const next = [...prev];
          const idx = next.findIndex((j) => j.id === e.job!.id);
          if (idx >= 0) next[idx] = e.job!;
          else next.unshift(e.job!);
          return next;
        });
        refresh().catch(console.error);
      }
    });
    return () => ws.close();
  }, [id, refresh]);

  const activeJob = useMemo(
    () => jobs.find((j) => j.status === "running" || j.status === "pending"),
    [jobs],
  );

  const runJob = async (kind: Job["kind"]) => {
    setBusy(kind);
    try {
      await api.startJob(id, kind);
      await refresh();
    } finally {
      setBusy(null);
    }
  };

  const addChannel = async () => {
    if (!channelForm.channel_url.trim()) return;
    setBusy("channel");
    try {
      await api.addChannel(id, channelForm);
      setChannelForm({ youtube_channel_id: "", display_name: "", channel_url: "" });
      await refresh();
    } finally {
      setBusy(null);
    }
  };

  const openTranscription = async (video: Video) => {
    setSelectedVideo(video);
    setTranscription(null);
    if (video.status === "complete") {
      try {
        const t = await api.getTranscription(video.id);
        setTranscription(t);
      } catch {
        setTranscription(null);
      }
    }
  };

  const doSearch = async () => {
    if (!searchQuery.trim()) return;
    const results = await api.search(id, searchQuery.trim());
    setSearchResults(results);
  };

  if (!project) {
    return <div className="text-white/50">Loading project…</div>;
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center gap-3">
        <Link to="/" className="inline-flex items-center gap-1 text-sm text-white/50 hover:text-white/80">
          <ChevronLeft className="h-4 w-4" /> Projects
        </Link>
        <h1 className="text-3xl font-semibold text-white">{project.name}</h1>
      </div>

      {stats && (
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <StatTile label="Videos tracked" value={stats.total_videos} />
          <StatTile label="Transcribed" value={stats.transcribed_videos} hint="Local Whisper only" />
          <StatTile label="In progress" value={stats.in_progress_videos} />
          <StatTile label="Failed" value={stats.failed_videos} />
        </div>
      )}

      {activeJob && (
        <Card className="border-[var(--color-accent)]/20">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="text-sm font-medium text-white">
                Job running: {activeJob.kind.replaceAll("_", " ")}
              </div>
              <div className="mt-1 text-xs text-white/50">
                {activeJob.progress.current_item ?? activeJob.progress.message ?? "Working…"}
              </div>
            </div>
            <Badge tone="accent">{activeJob.status}</Badge>
          </div>
          <div className="mt-4">
            <ProgressBar
              value={
                (activeJob.progress.completed / Math.max(1, activeJob.progress.total)) * 100
              }
            />
            <div className="mt-2 text-xs text-white/45">
              {activeJob.progress.completed} / {activeJob.progress.total}
            </div>
          </div>
        </Card>
      )}

      <div className="grid gap-6 xl:grid-cols-[1.1fr_0.9fr]">
        <div className="space-y-6">
          <Card>
            <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Play className="h-4 w-4 text-[var(--color-mint)]" />
                <h2 className="text-lg font-semibold">Batch jobs</h2>
              </div>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button variant="ghost" disabled={!!busy} onClick={() => runJob("sync_channels")}>
                <RefreshCw className="h-4 w-4" /> Sync channels
              </Button>
              <Button disabled={!!busy} onClick={() => runJob("transcribe_batch")}>
                <Download className="h-4 w-4" /> Transcribe batch
              </Button>
              <Button variant="ghost" disabled={!!busy} onClick={() => runJob("import_wiki")}>
                <BookOpen className="h-4 w-4" /> Import wiki
              </Button>
              <Button variant="danger" disabled={!!busy} onClick={() => runJob("delete_wiki")}>
                <Trash2 className="h-4 w-4" /> Delete wiki data
              </Button>
            </div>
            <p className="mt-3 text-xs leading-relaxed text-white/45">
              Place markdown wiki files in <code className="font-mono text-white/60">~/.yrt/imports/{id}/</code> before
              running Import wiki. Patch folders like <code className="font-mono">patch-32.2/</code> are detected automatically.
            </p>
          </Card>

          <Card>
            <div className="mb-4 flex items-center gap-2">
              <Youtube className="h-4 w-4 text-red-400" />
              <h2 className="text-lg font-semibold">Channels</h2>
            </div>
            <div className="grid gap-2 sm:grid-cols-3">
              <input
                className="rounded-xl border border-white/10 bg-black/20 px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-[var(--color-accent)]/30"
                placeholder="Channel URL"
                value={channelForm.channel_url}
                onChange={(e) => setChannelForm((f) => ({ ...f, channel_url: e.target.value }))}
              />
              <input
                className="rounded-xl border border-white/10 bg-black/20 px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-[var(--color-accent)]/30"
                placeholder="Display name"
                value={channelForm.display_name}
                onChange={(e) => setChannelForm((f) => ({ ...f, display_name: e.target.value }))}
              />
              <input
                className="rounded-xl border border-white/10 bg-black/20 px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-[var(--color-accent)]/30"
                placeholder="YouTube channel id (UC…)"
                value={channelForm.youtube_channel_id}
                onChange={(e) => setChannelForm((f) => ({ ...f, youtube_channel_id: e.target.value }))}
              />
            </div>
            <Button className="mt-3" variant="ghost" disabled={!!busy} onClick={addChannel}>
              Add channel
            </Button>
            <div className="mt-4 space-y-2">
              {channels.map((c) => (
                <div key={c.id} className="flex items-center justify-between rounded-xl bg-white/[0.03] px-3 py-2 text-sm">
                  <span className="text-white/85">{c.display_name}</span>
                  <span className="font-mono text-xs text-white/35">{c.youtube_channel_id}</span>
                </div>
              ))}
            </div>
          </Card>

          <Card>
            <div className="mb-4 flex items-center gap-2">
              <Layers className="h-4 w-4 text-[var(--color-gold)]" />
              <h2 className="text-lg font-semibold">Videos & transcriptions</h2>
            </div>
            <div className="max-h-[420px] space-y-2 overflow-auto pr-1">
              {videos.length === 0 ? (
                <div className="text-sm text-white/45">Sync channels to discover videos.</div>
              ) : (
                videos.map((v) => (
                  <button
                    key={v.id}
                    onClick={() => openTranscription(v)}
                    className="flex w-full items-start justify-between gap-3 rounded-xl border border-transparent bg-white/[0.02] px-3 py-3 text-left transition hover:border-white/10 hover:bg-white/[0.04]"
                  >
                    <div className="min-w-0">
                      <div className="truncate text-sm font-medium text-white/90">{v.title}</div>
                      <div className="mt-1 font-mono text-xs text-white/35">{v.youtube_video_id}</div>
                    </div>
                    <Badge tone={statusTone[v.status] ?? "neutral"}>{v.status}</Badge>
                  </button>
                ))
              )}
            </div>
          </Card>
        </div>

        <div className="space-y-6">
          <Card>
            <div className="mb-3 flex items-center gap-2">
              <Search className="h-4 w-4 text-[var(--color-mint)]" />
              <h2 className="text-lg font-semibold">Cross-reference search</h2>
            </div>
            <div className="flex gap-2">
              <input
                className="flex-1 rounded-xl border border-white/10 bg-black/20 px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-[var(--color-mint)]/30"
                placeholder="e.g. when to pivot to beasts on patch 32.2"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && doSearch()}
              />
              <Button variant="ghost" onClick={doSearch}>
                Search
              </Button>
            </div>
            <div className="mt-4 space-y-3">
              {searchResults.map((r, i) => (
                <div key={i} className="rounded-xl border border-white/5 bg-black/20 p-3">
                  <div className="flex items-center justify-between gap-2">
                    <div className="text-sm font-medium text-white/85">{r.chunk.title}</div>
                    <Badge tone={r.chunk.source_kind === "wiki" ? "success" : "accent"}>{r.chunk.source_kind}</Badge>
                  </div>
                  <p className="mt-2 text-sm leading-relaxed text-white/60">{r.chunk.content}</p>
                  <div className="mt-2 text-xs text-white/35">score {(r.score * 100).toFixed(1)}%</div>
                </div>
              ))}
            </div>
          </Card>

          <Card>
            <h2 className="mb-3 text-lg font-semibold">Wiki datasets</h2>
            {wiki.length === 0 ? (
              <p className="text-sm text-white/45">No wiki datasets imported yet.</p>
            ) : (
              <div className="space-y-2">
                {wiki.map((w) => (
                  <div key={w.id} className="rounded-xl bg-white/[0.03] px-3 py-2 text-sm">
                    <div className="font-medium text-white/85">{w.name}</div>
                    <div className="text-xs text-white/40">
                      {w.document_count} docs · {w.chunk_count} chunks
                    </div>
                  </div>
                ))}
              </div>
            )}
          </Card>

          <Card>
            <h2 className="mb-3 text-lg font-semibold">Transcript viewer</h2>
            {!selectedVideo ? (
              <p className="text-sm text-white/45">Select a video to view its local transcription.</p>
            ) : selectedVideo.status !== "complete" ? (
              <p className="text-sm text-white/45">
                <span className="text-white/75">{selectedVideo.title}</span> is {selectedVideo.status}.
              </p>
            ) : transcription ? (
              <div>
                <div className="mb-2 text-xs text-white/40">
                  Model: <span className="font-mono text-white/60">{transcription.model}</span>
                </div>
                <div className="max-h-80 space-y-2 overflow-auto rounded-xl bg-black/25 p-3">
                  {transcription.segments.map((s, i) => (
                    <div key={i} className="text-sm leading-relaxed text-white/75">
                      <span className="mr-2 font-mono text-xs text-[var(--color-mint)]/80">
                        [{formatMs(s.start_ms)}]
                      </span>
                      {s.text}
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <p className="text-sm text-white/45">Loading transcription…</p>
            )}
          </Card>
        </div>
      </div>
    </div>
  );
}

function formatMs(ms: number) {
  const s = Math.floor(ms / 1000);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${String(r).padStart(2, "0")}`;
}
