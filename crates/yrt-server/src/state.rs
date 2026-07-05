use std::sync::Arc;

use tokio::sync::broadcast;
use yrt_db::Database;
use yrt_jobs::{JobEvent, JobRunner};
use yrt_vector::VectorStore;

use crate::config::AppConfig;

pub struct AppState {
    pub db: Database,
    pub vector: VectorStore,
    pub runner: JobRunner,
    pub events: broadcast::Sender<JobEvent>,
    pub config: AppConfig,
}

pub type SharedState = Arc<AppState>;
