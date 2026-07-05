export type Project = {
  id: string;
  name: string;
  description?: string;
  created_at: string;
  updated_at: string;
};

export type ProjectStats = {
  total_videos: number;
  transcribed_videos: number;
  failed_videos: number;
  in_progress_videos: number;
};

export type Channel = {
  id: string;
  project_id: string;
  youtube_channel_id: string;
  display_name: string;
  channel_url: string;
  created_at: string;
};

export type VideoStatus =
  | "discovered"
  | "queued"
  | "downloading"
  | "transcribing"
  | "embedding"
  | "complete"
  | "failed"
  | "skipped";

export type Video = {
  id: string;
  project_id: string;
  channel_id: string;
  youtube_video_id: string;
  title: string;
  published_at?: string;
  duration_secs?: number;
  status: VideoStatus;
  error_message?: string;
  transcribed_at?: string;
};

export type TranscriptSegment = {
  start_ms: number;
  end_ms: number;
  text: string;
};

export type Transcription = {
  id: string;
  video_id: string;
  model: string;
  language?: string;
  full_text: string;
  segments: TranscriptSegment[];
  created_at: string;
};

export type JobKind =
  | "sync_channels"
  | "transcribe_batch"
  | "reindex_vectors"
  | "import_wiki"
  | "delete_wiki";

export type JobStatus = "pending" | "running" | "completed" | "failed" | "cancelled";

export type Job = {
  id: string;
  project_id: string;
  kind: JobKind;
  status: JobStatus;
  progress: {
    completed: number;
    total: number;
    current_item?: string;
    message?: string;
  };
  error_message?: string;
  created_at: string;
};

export type WikiDataset = {
  id: string;
  project_id: string;
  name: string;
  source_label: string;
  document_count: number;
  chunk_count: number;
  created_at: string;
};

export type SearchResult = {
  score: number;
  chunk: {
    id: string;
    title: string;
    content: string;
    source_kind: "transcription" | "wiki";
    metadata: Record<string, unknown>;
  };
};

const API = "/api";

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API}${path}`, {
    headers: { "Content-Type": "application/json", ...(init?.headers ?? {}) },
    ...init,
  });
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw new Error(body.error ?? res.statusText);
  }
  if (res.status === 204) return undefined as T;
  return res.json();
}

export const api = {
  health: () => request<{ status: string; transcription_model: string }>("/health"),
  listProjects: () => request<Project[]>("/projects"),
  createProject: (name: string, description?: string) =>
    request<Project>("/projects", {
      method: "POST",
      body: JSON.stringify({ name, description }),
    }),
  deleteProject: (id: string) => request<void>(`/projects/${id}`, { method: "DELETE" }),
  projectStats: (id: string) => request<ProjectStats>(`/projects/${id}/stats`),
  listChannels: (projectId: string) => request<Channel[]>(`/projects/${projectId}/channels`),
  addChannel: (
    projectId: string,
    body: { youtube_channel_id: string; display_name: string; channel_url: string },
  ) =>
    request<Channel>(`/projects/${projectId}/channels`, {
      method: "POST",
      body: JSON.stringify(body),
    }),
  listVideos: (projectId: string) => request<Video[]>(`/projects/${projectId}/videos`),
  listJobs: (projectId: string) => request<Job[]>(`/projects/${projectId}/jobs`),
  startJob: (projectId: string, kind: JobKind) =>
    request<Job>(`/projects/${projectId}/jobs`, {
      method: "POST",
      body: JSON.stringify({ kind }),
    }),
  getTranscription: (videoId: string) => request<Transcription>(`/videos/${videoId}/transcription`),
  listWiki: (projectId: string) => request<WikiDataset[]>(`/projects/${projectId}/wiki`),
  search: (projectId: string, q: string) =>
    request<SearchResult[]>(`/search?project_id=${projectId}&q=${encodeURIComponent(q)}`),
};

export function connectJobSocket(onEvent: (data: unknown) => void) {
  const proto = window.location.protocol === "https:" ? "wss" : "ws";
  const ws = new WebSocket(`${proto}://${window.location.host}/api/ws`);
  ws.onmessage = (ev) => {
    try {
      onEvent(JSON.parse(ev.data));
    } catch {
      /* ignore */
    }
  };
  return ws;
}
