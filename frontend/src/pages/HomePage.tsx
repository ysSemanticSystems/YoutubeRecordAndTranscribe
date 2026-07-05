import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { ArrowRight, Plus, Sparkles } from "lucide-react";
import { api, type Project } from "../api";
import { Button, Card } from "../components/ui";

export function HomePage() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [loading, setLoading] = useState(true);
  const [creating, setCreating] = useState(false);

  const load = () => {
    setLoading(true);
    api
      .listProjects()
      .then(setProjects)
      .finally(() => setLoading(false));
  };

  useEffect(load, []);

  const create = async () => {
    if (!name.trim()) return;
    setCreating(true);
    try {
      await api.createProject(name.trim(), description.trim() || undefined);
      setName("");
      setDescription("");
      load();
    } finally {
      setCreating(false);
    }
  };

  return (
    <div className="space-y-8">
      <section className="relative overflow-hidden rounded-3xl border border-white/10 bg-gradient-to-br from-[var(--color-surface-900)] to-[var(--color-surface-800)] p-8">
        <div className="absolute -right-10 -top-10 h-48 w-48 rounded-full bg-[var(--color-accent)]/10 blur-3xl" />
        <div className="relative max-w-2xl">
          <div className="mb-3 inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs text-white/70">
            <Sparkles className="h-3.5 w-3.5 text-[var(--color-gold)]" />
            Whisper large-v3-turbo on Apple Silicon
          </div>
          <h1 className="text-4xl font-semibold tracking-tight text-white">
            Turn commentary channels into searchable knowledge
          </h1>
          <p className="mt-3 text-base leading-relaxed text-white/60">
            Create projects, add YouTube channels, batch-transcribe with local ASR (never creator CC), and cross-reference
            against imported wiki datasets in your Docker vector store <span className="text-white/80">YoutubeRecordings</span>.
          </p>
        </div>
      </section>

      <div className="grid gap-6 lg:grid-cols-[360px_1fr]">
        <Card>
          <h2 className="text-lg font-semibold text-white">New project</h2>
          <p className="mt-1 text-sm text-white/50">e.g. Hearthstone Battlegrounds meta commentary</p>
          <div className="mt-4 space-y-3">
            <input
              className="w-full rounded-xl border border-white/10 bg-black/20 px-3 py-2.5 text-sm text-white outline-none ring-[var(--color-accent)]/40 focus:ring-2"
              placeholder="Project name"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <textarea
              className="min-h-24 w-full rounded-xl border border-white/10 bg-black/20 px-3 py-2.5 text-sm text-white outline-none ring-[var(--color-accent)]/40 focus:ring-2"
              placeholder="Optional description"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
            <Button onClick={create} disabled={creating || !name.trim()}>
              <Plus className="h-4 w-4" />
              Create project
            </Button>
          </div>
        </Card>

        <Card>
          <div className="mb-4 flex items-center justify-between">
            <h2 className="text-lg font-semibold text-white">Your projects</h2>
            <span className="text-xs text-white/40">{projects.length} total</span>
          </div>
          {loading ? (
            <div className="animate-pulse-soft text-sm text-white/50">Loading projects…</div>
          ) : projects.length === 0 ? (
            <div className="rounded-xl border border-dashed border-white/10 p-8 text-center text-sm text-white/45">
              No projects yet. Create your first one to start tracking channels and transcriptions.
            </div>
          ) : (
            <div className="space-y-3">
              {projects.map((p) => (
                <Link
                  key={p.id}
                  to={`/projects/${p.id}`}
                  className="group flex items-center justify-between rounded-xl border border-white/5 bg-white/[0.02] px-4 py-4 transition hover:border-white/15 hover:bg-white/[0.04]"
                >
                  <div>
                    <div className="font-medium text-white group-hover:text-[var(--color-accent-soft)]">{p.name}</div>
                    {p.description && <div className="mt-1 text-sm text-white/45">{p.description}</div>}
                  </div>
                  <ArrowRight className="h-4 w-4 text-white/30 transition group-hover:translate-x-0.5 group-hover:text-white/70" />
                </Link>
              ))}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
