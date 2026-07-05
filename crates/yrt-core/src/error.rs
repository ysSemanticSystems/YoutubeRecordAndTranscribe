use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("invalid YouTube video id: {0}")]
    InvalidVideoId(String),
    #[error("invalid YouTube channel id: {0}")]
    InvalidChannelId(String),
    #[error("project name cannot be empty")]
    EmptyProjectName,
    #[error("invalid job progress: completed {completed} exceeds total {total}")]
    InvalidJobProgress { completed: u32, total: u32 },
}
