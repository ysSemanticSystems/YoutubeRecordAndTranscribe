use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Core(#[from] yrt_core::CoreError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("not found: {entity} {id}")]
    NotFound { entity: &'static str, id: String },
    #[error("duplicate youtube video {video_id} in project")]
    DuplicateVideo { video_id: String },
}
