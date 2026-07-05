mod api;
mod config;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;
use yrt_db::Database;
use yrt_jobs::{JobEvent, JobRunner};
use yrt_transcribe::{TranscribeConfig, TranscribeEngine};
use yrt_vector::VectorStore;
use yrt_youtube::YoutubeClient;

use crate::config::AppConfig;
use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("yrt_server=info".parse()?))
        .init();

    let config = AppConfig::from_env()?;
    std::fs::create_dir_all(&config.data_dir)?;

    let db = Database::connect(&config.db_path).await?;
    let youtube = YoutubeClient::from_path_in_env().unwrap_or_else(|_| {
        tracing::warn!("yt-dlp not found; channel sync and download will fail until setup.sh runs");
        YoutubeClient::new(config.data_dir.join("bin/yt-dlp"))
    });
    let transcribe = TranscribeEngine::new(TranscribeConfig::default_for_data_dir(&config.data_dir));
    let vector = VectorStore::new(&config.qdrant_url);
    let (events, _) = broadcast::channel::<JobEvent>(256);
    let runner = JobRunner::new(
        db.clone(),
        youtube,
        transcribe,
        vector.clone(),
        config.data_dir.clone(),
        events.clone(),
    );

    let state = Arc::new(AppState {
        db,
        vector,
        runner,
        events,
        config: config.clone(),
    });

    let api = api::router(state.clone());
    let spa = ServeDir::new(&config.frontend_dist)
        .not_found_service(ServeFile::new(config.frontend_dist.join("index.html")));

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(spa)
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        );

    let addr: SocketAddr = config.bind_addr.parse()?;
    tracing::info!("YoutubeRecordAndTranscribe listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
