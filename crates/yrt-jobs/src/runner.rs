use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use tokio::sync::broadcast;
use uuid::Uuid;
use yrt_core::{
    Job, JobKind, JobStatus, KnowledgeSourceKind, Transcription, Video, VideoStatus, WikiDataset,
};
use yrt_db::Database;
use yrt_embed::{chunk_text, Embedder};
use yrt_transcribe::TranscribeEngine;
use yrt_vector::{IndexedChunk, VectorStore};
use yrt_youtube::YoutubeClient;

use crate::events::JobEvent;
use crate::wiki::{import_wiki_directory, WikiImportSummary};

#[derive(Clone)]
pub struct JobRunner {
    db: Database,
    youtube: Arc<YoutubeClient>,
    transcribe: Arc<TranscribeEngine>,
    vector: Arc<VectorStore>,
    data_dir: PathBuf,
    events: broadcast::Sender<JobEvent>,
}

impl JobRunner {
    pub fn new(
        db: Database,
        youtube: YoutubeClient,
        transcribe: TranscribeEngine,
        vector: VectorStore,
        data_dir: PathBuf,
        events: broadcast::Sender<JobEvent>,
    ) -> Self {
        Self {
            db,
            youtube: Arc::new(youtube),
            transcribe: Arc::new(transcribe),
            vector: Arc::new(vector),
            data_dir,
            events,
        }
    }

    pub async fn run_job(&self, job_id: Uuid) -> anyhow::Result<()> {
        let mut job = self.db.get_job(job_id).await?;
        job.status = JobStatus::Running;
        job.started_at = Some(Utc::now());
        self.db.update_job(&job).await?;
        self.emit(JobEvent::JobUpdated { job: job.clone() });

        let result = match job.kind {
            JobKind::SyncChannels => self.run_sync_channels(&mut job).await,
            JobKind::TranscribeBatch => self.run_transcribe_batch(&mut job).await,
            JobKind::ImportWiki => self.run_import_wiki(&mut job).await,
            JobKind::DeleteWiki => self.run_delete_wiki(&mut job).await,
            JobKind::ReindexVectors => self.run_reindex(&mut job).await,
        };

        match result {
            Ok(()) => {
                job.status = JobStatus::Completed;
                job.finished_at = Some(Utc::now());
            }
            Err(err) => {
                job.status = JobStatus::Failed;
                job.error_message = Some(err.to_string());
                job.finished_at = Some(Utc::now());
            }
        }
        self.db.update_job(&job).await?;
        self.emit(JobEvent::JobUpdated { job });
        Ok(())
    }

    async fn run_sync_channels(&self, job: &mut Job) -> anyhow::Result<()> {
        let channels = self.db.list_channels(job.project_id).await?;
        job.progress.total = channels.len() as u32;
        self.db.update_job(job).await?;
        self.emit(JobEvent::JobUpdated { job: job.clone() });

        for channel in channels {
            job.progress.current_item = Some(channel.display_name.clone());
            job.progress.message = Some("Listing channel videos".into());
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });

            let discovered = self
                .youtube
                .list_channel_videos(
                    &channel.youtube_channel_id,
                    &channel.channel_url,
                    None,
                )
                .await?;

            for cv in discovered {
                let existing = self
                    .db
                    .get_video_by_youtube_id(job.project_id, &cv.youtube_video_id)
                    .await?;
                if existing.is_some() {
                    continue;
                }
                let now = Utc::now();
                let video = Video {
                    id: Uuid::new_v4(),
                    project_id: job.project_id,
                    channel_id: channel.id,
                    youtube_video_id: cv.youtube_video_id,
                    title: cv.title,
                    published_at: cv.published_at,
                    duration_secs: cv.duration_secs,
                    status: VideoStatus::Discovered,
                    error_message: None,
                    transcribed_at: None,
                    created_at: now,
                    updated_at: now,
                };
                self.db.upsert_video(&video).await?;
            }
            job.progress.completed += 1;
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });
        }
        Ok(())
    }

    async fn run_transcribe_batch(&self, job: &mut Job) -> anyhow::Result<()> {
        let mut videos = self
            .db
            .list_videos_by_status(job.project_id, VideoStatus::Discovered)
            .await?;
        videos.extend(
            self.db
                .list_videos_by_status(job.project_id, VideoStatus::Queued)
                .await?,
        );
        videos.extend(
            self.db
                .list_videos_by_status(job.project_id, VideoStatus::Failed)
                .await?,
        );

        job.progress.total = videos.len() as u32;
        self.db.update_job(job).await?;
        self.emit(JobEvent::JobUpdated { job: job.clone() });

        let audio_dir = self.data_dir.join("audio");
        let mut embedder = Embedder::new()?;

        for video in videos {
            job.progress.current_item = Some(video.title.clone());
            job.progress.message = Some("Downloading audio".into());
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });

            if let Err(err) = self.process_video(&video, &audio_dir, &mut embedder).await {
                self.db
                    .update_video_status(video.id, VideoStatus::Failed, Some(&err.to_string()))
                    .await?;
                self.emit(JobEvent::JobLog {
                    job_id: job.id,
                    message: format!("Failed {}: {err}", video.youtube_video_id.as_str()),
                });
            }
            job.progress.completed += 1;
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });
        }
        Ok(())
    }

    async fn process_video(
        &self,
        video: &Video,
        audio_dir: &Path,
        embedder: &mut Embedder,
    ) -> anyhow::Result<()> {
        self.db
            .update_video_status(video.id, VideoStatus::Downloading, None)
            .await?;
        let wav = self
            .youtube
            .download_audio(&video.youtube_video_id, audio_dir)
            .await?;

        self.db
            .update_video_status(video.id, VideoStatus::Transcribing, None)
            .await?;
        let result = self.transcribe.transcribe_wav(&wav)?;
        let transcription = Transcription {
            id: Uuid::new_v4(),
            video_id: video.id,
            project_id: video.project_id,
            model: result.model,
            language: result.language,
            full_text: result.full_text.clone(),
            segments: result.segments,
            created_at: Utc::now(),
        };
        self.db.save_transcription(&transcription).await?;

        self.db
            .update_video_status(video.id, VideoStatus::Embedding, None)
            .await?;
        self.index_transcription(embedder, &transcription, &video.title)
            .await?;

        self.db
            .update_video_status(video.id, VideoStatus::Complete, None)
            .await?;
        let _ = std::fs::remove_file(wav);
        Ok(())
    }

    async fn index_transcription(
        &self,
        embedder: &mut Embedder,
        transcription: &Transcription,
        title: &str,
    ) -> anyhow::Result<()> {
        let chunks = chunk_text(&transcription.full_text, 900);
        if chunks.is_empty() {
            return Ok(());
        }
        let embeddings = embedder.embed(&chunks)?;
        let indexed: Vec<IndexedChunk> = chunks
            .into_iter()
            .zip(embeddings)
            .map(|(content, embedding)| IndexedChunk {
                chunk_id: Uuid::new_v4(),
                source_kind: KnowledgeSourceKind::Transcription,
                source_id: transcription.video_id,
                title: title.to_string(),
                content,
                metadata: serde_json::json!({
                    "model": transcription.model,
                    "video_id": transcription.video_id,
                }),
                embedding,
            })
            .collect();
        self.vector
            .upsert_chunks(transcription.project_id, &indexed)
            .await?;
        Ok(())
    }

    async fn run_import_wiki(&self, job: &mut Job) -> anyhow::Result<()> {
        let wiki_path = self
            .data_dir
            .join("imports")
            .join(job.project_id.to_string());
        let summary: WikiImportSummary = import_wiki_directory(&wiki_path)?;
        job.progress.total = summary.chunk_count.max(1);
        self.db.update_job(job).await?;

        let mut embedder = Embedder::new()?;
        let dataset_id = Uuid::new_v4();
        let mut indexed = Vec::new();
        for doc in summary.documents {
            let chunks = chunk_text(&doc.content, 900);
            let embeddings = embedder.embed(&chunks)?;
            for (content, embedding) in chunks.into_iter().zip(embeddings) {
                indexed.push(IndexedChunk {
                    chunk_id: Uuid::new_v4(),
                    source_kind: KnowledgeSourceKind::Wiki,
                    source_id: dataset_id,
                    title: doc.title.clone(),
                    content,
                    metadata: serde_json::json!({
                        "path": doc.path,
                        "patch": doc.patch_tag,
                    }),
                    embedding,
                });
            }
            job.progress.completed += 1;
            job.progress.current_item = Some(doc.title);
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });
        }
        self.vector
            .upsert_chunks(job.project_id, &indexed)
            .await?;
        let dataset = WikiDataset {
            id: dataset_id,
            project_id: job.project_id,
            name: summary.name,
            source_label: wiki_path.display().to_string(),
            document_count: summary.document_count,
            chunk_count: summary.chunk_count,
            created_at: Utc::now(),
        };
        self.db.save_wiki_dataset(&dataset).await?;
        Ok(())
    }

    async fn run_delete_wiki(&self, job: &mut Job) -> anyhow::Result<()> {
        let datasets = self.db.list_wiki_datasets(job.project_id).await?;
        job.progress.total = datasets.len() as u32;
        for dataset in datasets {
            self.vector
                .delete_by_source(job.project_id, dataset.id)
                .await?;
            self.db.delete_wiki_dataset(dataset.id).await?;
            job.progress.completed += 1;
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });
        }
        Ok(())
    }

    async fn run_reindex(&self, job: &mut Job) -> anyhow::Result<()> {
        let videos = self
            .db
            .list_videos_by_status(job.project_id, VideoStatus::Complete)
            .await?;
        job.progress.total = videos.len() as u32;
        let mut embedder = Embedder::new()?;
        for video in videos {
            if let Some(transcription) = self.db.get_transcription(video.id).await? {
                self.index_transcription(&mut embedder, &transcription, &video.title)
                    .await?;
            }
            job.progress.completed += 1;
            self.db.update_job(job).await?;
            self.emit(JobEvent::JobUpdated { job: job.clone() });
        }
        Ok(())
    }

    fn emit(&self, event: JobEvent) {
        let _ = self.events.send(event);
    }
}
