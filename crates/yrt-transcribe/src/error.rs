use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranscribeError {
    #[error("whisper model not found at {0}")]
    ModelNotFound(String),
    #[error("whisper-cli not found at {0}; run scripts/setup.sh")]
    CliNotFound(String),
    #[error("failed to load audio: {0}")]
    AudioLoad(String),
    #[error("whisper inference failed: {0}")]
    Inference(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
