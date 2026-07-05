use thiserror::Error;

#[derive(Debug, Error)]
pub enum VectorError {
    #[error("qdrant request failed: {0}")]
    Request(String),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
