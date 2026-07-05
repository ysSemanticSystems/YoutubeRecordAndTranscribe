use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ids::{YoutubeChannelId, YoutubeVideoId};
use crate::CoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Project {
    pub fn validate_name(name: &str) -> Result<(), CoreError> {
        if name.trim().is_empty() {
            return Err(CoreError::EmptyProjectName);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: Uuid,
    pub project_id: Uuid,
    pub youtube_channel_id: YoutubeChannelId,
    pub display_name: String,
    pub channel_url: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoStatus {
    Discovered,
    Queued,
    Downloading,
    Transcribing,
    Embedding,
    Complete,
    Failed,
    Skipped,
}

impl VideoStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::Failed | Self::Skipped)
    }

    pub fn is_transcribed(self) -> bool {
        matches!(self, Self::Complete | Self::Embedding)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    pub id: Uuid,
    pub project_id: Uuid,
    pub channel_id: Uuid,
    pub youtube_video_id: YoutubeVideoId,
    pub title: String,
    pub published_at: Option<DateTime<Utc>>,
    pub duration_secs: Option<u32>,
    pub status: VideoStatus,
    pub error_message: Option<String>,
    pub transcribed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcription {
    pub id: Uuid,
    pub video_id: Uuid,
    pub project_id: Uuid,
    pub model: String,
    pub language: Option<String>,
    pub full_text: String,
    pub segments: Vec<TranscriptSegment>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    SyncChannels,
    TranscribeBatch,
    ReindexVectors,
    ImportWiki,
    DeleteWiki,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobProgress {
    pub completed: u32,
    pub total: u32,
    pub current_item: Option<String>,
    pub message: Option<String>,
}

impl JobProgress {
    pub fn new(total: u32) -> Self {
        Self {
            completed: 0,
            total,
            current_item: None,
            message: None,
        }
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if self.completed > self.total {
            return Err(CoreError::InvalidJobProgress {
                completed: self.completed,
                total: self.total,
            });
        }
        Ok(())
    }

    pub fn percent(&self) -> f32 {
        if self.total == 0 {
            100.0
        } else {
            (self.completed as f32 / self.total as f32) * 100.0
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: Uuid,
    pub project_id: Uuid,
    pub kind: JobKind,
    pub status: JobStatus,
    pub progress: JobProgress,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiDataset {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub source_label: String,
    pub document_count: u32,
    pub chunk_count: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeSourceKind {
    Transcription,
    Wiki,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeChunk {
    pub id: Uuid,
    pub project_id: Uuid,
    pub source_kind: KnowledgeSourceKind,
    pub source_id: Uuid,
    pub title: String,
    pub content: String,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    pub chunk: KnowledgeChunk,
    pub score: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_project_name() {
        assert_eq!(
            Project::validate_name("   ").unwrap_err(),
            CoreError::EmptyProjectName
        );
    }

    #[test]
    fn job_progress_percent() {
        let p = JobProgress {
            completed: 3,
            total: 10,
            current_item: None,
            message: None,
        };
        assert!((p.percent() - 30.0).abs() < 0.001);
    }

    #[test]
    fn terminal_video_statuses() {
        assert!(VideoStatus::Complete.is_terminal());
        assert!(!VideoStatus::Transcribing.is_terminal());
        assert!(VideoStatus::Complete.is_transcribed());
    }
}
