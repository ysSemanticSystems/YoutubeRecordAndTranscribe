import { useEffect, useState } from "react";
import { Link, Route, Routes } from "react-router-dom";
import { Mic2, Radio } from "lucide-react";
import { api } from "./api";
import { HomePage } from "./pages/HomePage";
import { ProjectPage } from "./pages/ProjectPage";

export default function App() {
  const [health, setHealth] = useState<string>("checking");

  useEffect(() => {
    api.health()
      .then((h) => setHealth(h.status))
      .catch(() => setHealth("offline"));
  }, []);

  return (
    <div className="min-h-screen">
      <header className="sticky top-0 z-50 border-b border-white/5 glass">
        <div className="mx-auto flex max-w-7xl items-center justify-between px-6 py-4">
          <Link to="/" className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-gradient-to-br from-[var(--color-accent)] to-[var(--color-mint)] shadow-lg shadow-orange-500/20">
              <Mic2 className="h-5 w-5 text-white" />
            </div>
            <div>
              <div className="text-sm font-semibold tracking-wide text-white">YoutubeRecordAndTranscribe</div>
              <div className="text-xs text-white/50">Local Whisper · No YouTube CC</div>
            </div>
          </Link>
          <div className="flex items-center gap-2 rounded-full border border-white/10 bg-white/5 px-3 py-1.5 text-xs">
            <Radio className={`h-3.5 w-3.5 ${health === "ok" ? "text-[var(--color-mint)]" : "text-[var(--color-accent)]"}`} />
            <span className="text-white/70">{health === "ok" ? "Systems ready" : health}</span>
          </div>
        </div>
      </header>
      <main className="mx-auto max-w-7xl px-6 py-8">
        <Routes>
          <Route path="/" element={<HomePage />} />
          <Route path="/projects/:id" element={<ProjectPage />} />
        </Routes>
      </main>
    </div>
  );
}
