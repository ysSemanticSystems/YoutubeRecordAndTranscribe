use thiserror::Error;

#[derive(Debug, Error)]
pub enum YoutubeError {
    #[error("yt-dlp not found at {0}; run scripts/setup.sh")]
    YtDlpNotFound(String),
    #[error("yt-dlp failed: {stderr}")]
    CommandFailed { stderr: String },
    #[error("failed to parse yt-dlp output: {0}")]
    Parse(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Core(#[from] yrt_core::CoreError),
}
