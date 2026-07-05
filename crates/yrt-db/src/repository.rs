use std::path::Path;

use chrono::{DateTime, Utc};
use sqlx::{sqlite::SqlitePoolOptions, Row, SqlitePool};
use uuid::Uuid;
use yrt_core::{
    Channel, Job, JobKind, JobProgress, JobStatus, Project, Transcription,
    Video, VideoStatus, WikiDataset, YoutubeChannelId, YoutubeVideoId,
};

use crate::DbError;

const MIGRATIONS: &[&str] = &[include_str!("../migrations/001_init.sql")];

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let url = format!("sqlite:{}?mode=rwc", path.display());
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect(&url)
            .await?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    pub async fn connect_in_memory() -> Result<Self, DbError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    async fn migrate(&self) -> Result<(), DbError> {
        for sql in MIGRATIONS {
            sqlx::raw_sql(sql).execute(&self.pool).await?;
        }
        Ok(())
    }

    pub async fn create_project(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Project, DbError> {
        Project::validate_name(name)?;
        let id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO projects (id, name, description, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(name.trim())
        .bind(description)
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Project {
            id,
            name: name.trim().to_string(),
            description: description.map(str::to_string),
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn list_projects(&self) -> Result<Vec<Project>, DbError> {
        let rows = sqlx::query("SELECT id, name, description, created_at, updated_at FROM projects ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(map_project).collect()
    }

    pub async fn get_project(&self, id: Uuid) -> Result<Project, DbError> {
        let row = sqlx::query(
            "SELECT id, name, description, created_at, updated_at FROM projects WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DbError::NotFound {
            entity: "project",
            id: id.to_string(),
        })?;
        map_project(row)
    }

    pub async fn delete_project(&self, id: Uuid) -> Result<(), DbError> {
        let result = sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(DbError::NotFound {
                entity: "project",
                id: id.to_string(),
            });
        }
        Ok(())
    }

    pub async fn add_channel(
        &self,
        project_id: Uuid,
        youtube_channel_id: &YoutubeChannelId,
        display_name: &str,
        channel_url: &str,
    ) -> Result<Channel, DbError> {
        let _ = self.get_project(project_id).await?;
        let id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO channels (id, project_id, youtube_channel_id, display_name, channel_url, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(project_id.to_string())
        .bind(youtube_channel_id.as_str())
        .bind(display_name)
        .bind(channel_url)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Channel {
            id,
            project_id,
            youtube_channel_id: youtube_channel_id.clone(),
            display_name: display_name.to_string(),
            channel_url: channel_url.to_string(),
            created_at: now,
        })
    }

    pub async fn list_channels(&self, project_id: Uuid) -> Result<Vec<Channel>, DbError> {
        let rows = sqlx::query(
            "SELECT id, project_id, youtube_channel_id, display_name, channel_url, created_at
             FROM channels WHERE project_id = ? ORDER BY display_name",
        )
        .bind(project_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(map_channel).collect()
    }

    pub async fn upsert_video(&self, video: &Video) -> Result<Video, DbError> {
        sqlx::query(
            "INSERT INTO videos (
                id, project_id, channel_id, youtube_video_id, title, published_at, duration_secs,
                status, error_message, transcribed_at, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_id, youtube_video_id) DO UPDATE SET
                title = excluded.title,
                published_at = excluded.published_at,
                duration_secs = excluded.duration_secs,
                status = excluded.status,
                error_message = excluded.error_message,
                transcribed_at = excluded.transcribed_at,
                updated_at = excluded.updated_at",
        )
        .bind(video.id.to_string())
        .bind(video.project_id.to_string())
        .bind(video.channel_id.to_string())
        .bind(video.youtube_video_id.as_str())
        .bind(&video.title)
        .bind(video.published_at.map(|d| d.to_rfc3339()))
        .bind(video.duration_secs.map(|d| d as i64))
        .bind(video_status_str(video.status))
        .bind(&video.error_message)
        .bind(video.transcribed_at.map(|d| d.to_rfc3339()))
        .bind(video.created_at.to_rfc3339())
        .bind(video.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(video.clone())
    }

    pub async fn list_videos(&self, project_id: Uuid) -> Result<Vec<Video>, DbError> {
        let rows = sqlx::query(
            "SELECT id, project_id, channel_id, youtube_video_id, title, published_at, duration_secs,
                    status, error_message, transcribed_at, created_at, updated_at
             FROM videos WHERE project_id = ? ORDER BY published_at DESC NULLS LAST",
        )
        .bind(project_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(map_video).collect()
    }

    pub async fn get_video_by_youtube_id(
        &self,
        project_id: Uuid,
        youtube_video_id: &YoutubeVideoId,
    ) -> Result<Option<Video>, DbError> {
        let row = sqlx::query(
            "SELECT id, project_id, channel_id, youtube_video_id, title, published_at, duration_secs,
                    status, error_message, transcribed_at, created_at, updated_at
             FROM videos WHERE project_id = ? AND youtube_video_id = ?",
        )
        .bind(project_id.to_string())
        .bind(youtube_video_id.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.map(map_video).transpose()
    }

    pub async fn list_videos_by_status(
        &self,
        project_id: Uuid,
        status: VideoStatus,
    ) -> Result<Vec<Video>, DbError> {
        let rows = sqlx::query(
            "SELECT id, project_id, channel_id, youtube_video_id, title, published_at, duration_secs,
                    status, error_message, transcribed_at, created_at, updated_at
             FROM videos WHERE project_id = ? AND status = ? ORDER BY created_at",
        )
        .bind(project_id.to_string())
        .bind(video_status_str(status))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(map_video).collect()
    }

    pub async fn update_video_status(
        &self,
        video_id: Uuid,
        status: VideoStatus,
        error_message: Option<&str>,
    ) -> Result<(), DbError> {
        let now = Utc::now();
        let transcribed_at = if status == VideoStatus::Complete {
            Some(now.to_rfc3339())
        } else {
            None
        };
        sqlx::query(
            "UPDATE videos SET status = ?, error_message = ?, transcribed_at = COALESCE(?, transcribed_at), updated_at = ? WHERE id = ?",
        )
        .bind(video_status_str(status))
        .bind(error_message)
        .bind(transcribed_at)
        .bind(now.to_rfc3339())
        .bind(video_id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn save_transcription(&self, t: &Transcription) -> Result<(), DbError> {
        let segments = serde_json::to_string(&t.segments)?;
        sqlx::query(
            "INSERT INTO transcriptions (id, video_id, project_id, model, language, full_text, segments, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(video_id) DO UPDATE SET
                model = excluded.model,
                language = excluded.language,
                full_text = excluded.full_text,
                segments = excluded.segments,
                created_at = excluded.created_at",
        )
        .bind(t.id.to_string())
        .bind(t.video_id.to_string())
        .bind(t.project_id.to_string())
        .bind(&t.model)
        .bind(&t.language)
        .bind(&t.full_text)
        .bind(segments)
        .bind(t.created_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_transcription(&self, video_id: Uuid) -> Result<Option<Transcription>, DbError> {
        let row = sqlx::query(
            "SELECT id, video_id, project_id, model, language, full_text, segments, created_at
             FROM transcriptions WHERE video_id = ?",
        )
        .bind(video_id.to_string())
        .fetch_optional(&self.pool)
        .await?;
        row.map(map_transcription).transpose()
    }

    pub async fn create_job(
        &self,
        project_id: Uuid,
        kind: JobKind,
        total: u32,
    ) -> Result<Job, DbError> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let progress = JobProgress::new(total);
        sqlx::query(
            "INSERT INTO jobs (id, project_id, kind, status, completed, total, current_item, message, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(project_id.to_string())
        .bind(job_kind_str(kind))
        .bind(job_status_str(JobStatus::Pending))
        .bind(progress.completed as i64)
        .bind(progress.total as i64)
        .bind::<Option<String>>(None)
        .bind::<Option<String>>(None)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(Job {
            id,
            project_id,
            kind,
            status: JobStatus::Pending,
            progress,
            error_message: None,
            created_at: now,
            started_at: None,
            finished_at: None,
        })
    }

    pub async fn update_job(&self, job: &Job) -> Result<(), DbError> {
        job.progress.validate()?;
        sqlx::query(
            "UPDATE jobs SET status = ?, completed = ?, total = ?, current_item = ?, message = ?,
             error_message = ?, started_at = ?, finished_at = ? WHERE id = ?",
        )
        .bind(job_status_str(job.status))
        .bind(job.progress.completed as i64)
        .bind(job.progress.total as i64)
        .bind(&job.progress.current_item)
        .bind(&job.progress.message)
        .bind(&job.error_message)
        .bind(job.started_at.map(|d| d.to_rfc3339()))
        .bind(job.finished_at.map(|d| d.to_rfc3339()))
        .bind(job.id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_job(&self, id: Uuid) -> Result<Job, DbError> {
        let row = sqlx::query(
            "SELECT id, project_id, kind, status, completed, total, current_item, message,
                    error_message, created_at, started_at, finished_at
             FROM jobs WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DbError::NotFound {
            entity: "job",
            id: id.to_string(),
        })?;
        map_job(row)
    }

    pub async fn list_jobs(&self, project_id: Uuid) -> Result<Vec<Job>, DbError> {
        let rows = sqlx::query(
            "SELECT id, project_id, kind, status, completed, total, current_item, message,
                    error_message, created_at, started_at, finished_at
             FROM jobs WHERE project_id = ? ORDER BY created_at DESC",
        )
        .bind(project_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(map_job).collect()
    }

    pub async fn save_wiki_dataset(&self, dataset: &WikiDataset) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO wiki_datasets (id, project_id, name, source_label, document_count, chunk_count, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                document_count = excluded.document_count,
                chunk_count = excluded.chunk_count",
        )
        .bind(dataset.id.to_string())
        .bind(dataset.project_id.to_string())
        .bind(&dataset.name)
        .bind(&dataset.source_label)
        .bind(dataset.document_count as i64)
        .bind(dataset.chunk_count as i64)
        .bind(dataset.created_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_wiki_datasets(&self, project_id: Uuid) -> Result<Vec<WikiDataset>, DbError> {
        let rows = sqlx::query(
            "SELECT id, project_id, name, source_label, document_count, chunk_count, created_at
             FROM wiki_datasets WHERE project_id = ? ORDER BY created_at DESC",
        )
        .bind(project_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(map_wiki_dataset).collect()
    }

    pub async fn delete_wiki_dataset(&self, id: Uuid) -> Result<WikiDataset, DbError> {
        let row = sqlx::query(
            "SELECT id, project_id, name, source_label, document_count, chunk_count, created_at
             FROM wiki_datasets WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DbError::NotFound {
            entity: "wiki_dataset",
            id: id.to_string(),
        })?;
        let dataset = map_wiki_dataset(row)?;
        sqlx::query("DELETE FROM wiki_datasets WHERE id = ?")
            .bind(id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(dataset)
    }

    pub async fn project_stats(&self, project_id: Uuid) -> Result<ProjectStats, DbError> {
        let row = sqlx::query(
            "SELECT
                COUNT(*) as total,
                SUM(CASE WHEN status = 'complete' THEN 1 ELSE 0 END) as transcribed,
                SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END) as failed,
                SUM(CASE WHEN status IN ('queued','downloading','transcribing','embedding') THEN 1 ELSE 0 END) as in_progress
             FROM videos WHERE project_id = ?",
        )
        .bind(project_id.to_string())
        .fetch_one(&self.pool)
        .await?;
        Ok(ProjectStats {
            total_videos: row.get::<i64, _>("total") as u32,
            transcribed_videos: row.get::<i64, _>("transcribed") as u32,
            failed_videos: row.get::<i64, _>("failed") as u32,
            in_progress_videos: row.get::<i64, _>("in_progress") as u32,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ProjectStats {
    pub total_videos: u32,
    pub transcribed_videos: u32,
    pub failed_videos: u32,
    pub in_progress_videos: u32,
}

fn parse_dt(value: &str) -> Result<DateTime<Utc>, DbError> {
    Ok(DateTime::parse_from_rfc3339(value)
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))?
        .with_timezone(&Utc))
}

fn map_project(row: sqlx::sqlite::SqliteRow) -> Result<Project, DbError> {
    Ok(Project {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        name: row.get("name"),
        description: row.get("description"),
        created_at: parse_dt(row.get("created_at"))?,
        updated_at: parse_dt(row.get("updated_at"))?,
    })
}

fn map_channel(row: sqlx::sqlite::SqliteRow) -> Result<Channel, DbError> {
    Ok(Channel {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        project_id: Uuid::parse_str(row.get("project_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        youtube_channel_id: YoutubeChannelId::parse(row.get::<String, _>("youtube_channel_id"))?,
        display_name: row.get("display_name"),
        channel_url: row.get("channel_url"),
        created_at: parse_dt(row.get("created_at"))?,
    })
}

fn map_video(row: sqlx::sqlite::SqliteRow) -> Result<Video, DbError> {
    let published_at: Option<String> = row.get("published_at");
    let transcribed_at: Option<String> = row.get("transcribed_at");
    Ok(Video {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        project_id: Uuid::parse_str(row.get("project_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        channel_id: Uuid::parse_str(row.get("channel_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        youtube_video_id: YoutubeVideoId::parse(row.get::<String, _>("youtube_video_id"))?,
        title: row.get("title"),
        published_at: published_at
            .map(|s| parse_dt(&s))
            .transpose()?,
        duration_secs: row.get::<Option<i64>, _>("duration_secs").map(|d| d as u32),
        status: parse_video_status(row.get("status")),
        error_message: row.get("error_message"),
        transcribed_at: transcribed_at
            .map(|s| parse_dt(&s))
            .transpose()?,
        created_at: parse_dt(row.get("created_at"))?,
        updated_at: parse_dt(row.get("updated_at"))?,
    })
}

fn map_transcription(row: sqlx::sqlite::SqliteRow) -> Result<Transcription, DbError> {
    let segments: String = row.get("segments");
    Ok(Transcription {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        video_id: Uuid::parse_str(row.get("video_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        project_id: Uuid::parse_str(row.get("project_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        model: row.get("model"),
        language: row.get("language"),
        full_text: row.get("full_text"),
        segments: serde_json::from_str(&segments)?,
        created_at: parse_dt(row.get("created_at"))?,
    })
}

fn map_job(row: sqlx::sqlite::SqliteRow) -> Result<Job, DbError> {
    let started_at: Option<String> = row.get("started_at");
    let finished_at: Option<String> = row.get("finished_at");
    Ok(Job {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        project_id: Uuid::parse_str(row.get("project_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        kind: parse_job_kind(row.get("kind")),
        status: parse_job_status(row.get("status")),
        progress: JobProgress {
            completed: row.get::<i64, _>("completed") as u32,
            total: row.get::<i64, _>("total") as u32,
            current_item: row.get("current_item"),
            message: row.get("message"),
        },
        error_message: row.get("error_message"),
        created_at: parse_dt(row.get("created_at"))?,
        started_at: started_at.map(|s| parse_dt(&s)).transpose()?,
        finished_at: finished_at.map(|s| parse_dt(&s)).transpose()?,
    })
}

fn map_wiki_dataset(row: sqlx::sqlite::SqliteRow) -> Result<WikiDataset, DbError> {
    Ok(WikiDataset {
        id: Uuid::parse_str(row.get("id")).map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        project_id: Uuid::parse_str(row.get("project_id"))
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        name: row.get("name"),
        source_label: row.get("source_label"),
        document_count: row.get::<i64, _>("document_count") as u32,
        chunk_count: row.get::<i64, _>("chunk_count") as u32,
        created_at: parse_dt(row.get("created_at"))?,
    })
}

fn video_status_str(status: VideoStatus) -> &'static str {
    match status {
        VideoStatus::Discovered => "discovered",
        VideoStatus::Queued => "queued",
        VideoStatus::Downloading => "downloading",
        VideoStatus::Transcribing => "transcribing",
        VideoStatus::Embedding => "embedding",
        VideoStatus::Complete => "complete",
        VideoStatus::Failed => "failed",
        VideoStatus::Skipped => "skipped",
    }
}

fn parse_video_status(value: &str) -> VideoStatus {
    match value {
        "discovered" => VideoStatus::Discovered,
        "queued" => VideoStatus::Queued,
        "downloading" => VideoStatus::Downloading,
        "transcribing" => VideoStatus::Transcribing,
        "embedding" => VideoStatus::Embedding,
        "complete" => VideoStatus::Complete,
        "failed" => VideoStatus::Failed,
        "skipped" => VideoStatus::Skipped,
        _ => VideoStatus::Discovered,
    }
}

fn job_kind_str(kind: JobKind) -> &'static str {
    match kind {
        JobKind::SyncChannels => "sync_channels",
        JobKind::TranscribeBatch => "transcribe_batch",
        JobKind::ReindexVectors => "reindex_vectors",
        JobKind::ImportWiki => "import_wiki",
        JobKind::DeleteWiki => "delete_wiki",
    }
}

fn parse_job_kind(value: &str) -> JobKind {
    match value {
        "sync_channels" => JobKind::SyncChannels,
        "transcribe_batch" => JobKind::TranscribeBatch,
        "reindex_vectors" => JobKind::ReindexVectors,
        "import_wiki" => JobKind::ImportWiki,
        "delete_wiki" => JobKind::DeleteWiki,
        _ => JobKind::SyncChannels,
    }
}

fn job_status_str(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Pending => "pending",
        JobStatus::Running => "running",
        JobStatus::Completed => "completed",
        JobStatus::Failed => "failed",
        JobStatus::Cancelled => "cancelled",
    }
}

fn parse_job_status(value: &str) -> JobStatus {
    match value {
        "pending" => JobStatus::Pending,
        "running" => JobStatus::Running,
        "completed" => JobStatus::Completed,
        "failed" => JobStatus::Failed,
        "cancelled" => JobStatus::Cancelled,
        _ => JobStatus::Pending,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrt_core::TranscriptSegment;

    async fn test_db() -> Database {
        Database::connect_in_memory().await.expect("db")
    }

    #[tokio::test]
    async fn project_crud_roundtrip() {
        let db = test_db().await;
        let project = db
            .create_project("Hearthstone Battlegrounds", Some("Meta commentary"))
            .await
            .unwrap();
        let listed = db.list_projects().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, project.name);
    }

    #[tokio::test]
    async fn video_upsert_is_idempotent() {
        let db = test_db().await;
        let project = db.create_project("Test", None).await.unwrap();
        let channel = db
            .add_channel(
                project.id,
                &YoutubeChannelId::parse("UCtest").unwrap(),
                "Channel",
                "https://youtube.com/@test",
            )
            .await
            .unwrap();
        let now = Utc::now();
        let video = Video {
            id: Uuid::new_v4(),
            project_id: project.id,
            channel_id: channel.id,
            youtube_video_id: YoutubeVideoId::parse("dQw4w9WgXcQ").unwrap(),
            title: "First".into(),
            published_at: None,
            duration_secs: Some(120),
            status: VideoStatus::Discovered,
            error_message: None,
            transcribed_at: None,
            created_at: now,
            updated_at: now,
        };
        db.upsert_video(&video).await.unwrap();
        let mut updated = video.clone();
        updated.title = "Updated".into();
        db.upsert_video(&updated).await.unwrap();
        let videos = db.list_videos(project.id).await.unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].title, "Updated");
    }

    #[tokio::test]
    async fn transcription_persists_segments() {
        let db = test_db().await;
        let project = db.create_project("Test", None).await.unwrap();
        let channel = db
            .add_channel(
                project.id,
                &YoutubeChannelId::parse("UCtest").unwrap(),
                "Channel",
                "https://youtube.com/@test",
            )
            .await
            .unwrap();
        let video_id = Uuid::new_v4();
        let now = Utc::now();
        db.upsert_video(&Video {
            id: video_id,
            project_id: project.id,
            channel_id: channel.id,
            youtube_video_id: YoutubeVideoId::parse("abcdefghijk").unwrap(),
            title: "Video".into(),
            published_at: None,
            duration_secs: None,
            status: VideoStatus::Transcribing,
            error_message: None,
            transcribed_at: None,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
        let transcription = Transcription {
            id: Uuid::new_v4(),
            video_id,
            project_id: project.id,
            model: "whisper-large-v3-turbo".into(),
            language: Some("en".into()),
            full_text: "Hello world".into(),
            segments: vec![TranscriptSegment {
                start_ms: 0,
                end_ms: 1000,
                text: "Hello world".into(),
            }],
            created_at: now,
        };
        db.save_transcription(&transcription).await.unwrap();
        let loaded = db.get_transcription(video_id).await.unwrap().unwrap();
        assert_eq!(loaded.full_text, "Hello world");
        assert_eq!(loaded.segments.len(), 1);
    }
}
