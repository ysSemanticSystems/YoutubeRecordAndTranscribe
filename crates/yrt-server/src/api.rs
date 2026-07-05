use std::sync::Arc;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::task;
use uuid::Uuid;
use yrt_core::{JobKind, YoutubeChannelId};
use yrt_db::ProjectStats;
use yrt_embed::Embedder;

use crate::state::SharedState;

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/projects", get(list_projects).post(create_project))
        .route("/projects/{id}", get(get_project).delete(delete_project))
        .route("/projects/{id}/stats", get(project_stats))
        .route("/projects/{id}/channels", get(list_channels).post(add_channel))
        .route("/projects/{id}/videos", get(list_videos))
        .route("/projects/{id}/jobs", get(list_jobs).post(start_job))
        .route("/projects/{id}/wiki", get(list_wiki))
        .route("/videos/{id}/transcription", get(get_transcription))
        .route("/search", get(search))
        .route("/ws", get(ws_handler))
        .with_state(state)
}

async fn health(State(state): State<SharedState>) -> impl IntoResponse {
    let db_ok = state.db.list_projects().await.is_ok();
    let vector_ok = state.vector.health().await.unwrap_or(false);
    Json(serde_json::json!({
        "status": if db_ok && vector_ok { "ok" } else { "degraded" },
        "database": db_ok,
        "vector_store": vector_ok,
        "transcription_model": "whisper-large-v3-turbo",
    }))
}

#[derive(Deserialize)]
struct CreateProjectBody {
    name: String,
    description: Option<String>,
}

async fn create_project(
    State(state): State<SharedState>,
    Json(body): Json<CreateProjectBody>,
) -> Result<Json<serde_json::Value>, AppError> {
    let project = state
        .db
        .create_project(&body.name, body.description.as_deref())
        .await?;
    if let Err(err) = state.vector.ensure_collection(project.id).await {
        tracing::warn!("vector collection setup deferred: {err}");
    }
    Ok(Json(serde_json::to_value(project)?))
}

async fn list_projects(State(state): State<SharedState>) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.db.list_projects().await?)?))
}

async fn get_project(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(state.db.get_project(id).await?)?))
}

async fn delete_project(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    state.db.delete_project(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn project_stats(
    State(state): State<SharedState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ProjectStats>, AppError> {
    Ok(Json(state.db.project_stats(id).await?))
}

#[derive(Deserialize)]
struct AddChannelBody {
    youtube_channel_id: String,
    display_name: String,
    channel_url: String,
}

async fn add_channel(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
    Json(body): Json<AddChannelBody>,
) -> Result<Json<serde_json::Value>, AppError> {
    let channel = state
        .db
        .add_channel(
            project_id,
            &YoutubeChannelId::parse(&body.youtube_channel_id)?,
            &body.display_name,
            &body.channel_url,
        )
        .await?;
    Ok(Json(serde_json::to_value(channel)?))
}

async fn list_channels(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(
        state.db.list_channels(project_id).await?,
    )?))
}

async fn list_videos(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(
        state.db.list_videos(project_id).await?,
    )?))
}

async fn get_transcription(
    State(state): State<SharedState>,
    Path(video_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let transcription = state
        .db
        .get_transcription(video_id)
        .await?
        .ok_or(AppError::NotFound("transcription"))?;
    Ok(Json(serde_json::to_value(transcription)?))
}

#[derive(Deserialize)]
struct StartJobBody {
    kind: JobKind,
    #[serde(default)]
    total: Option<u32>,
}

async fn start_job(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
    Json(body): Json<StartJobBody>,
) -> Result<Json<serde_json::Value>, AppError> {
    let total = body.total.unwrap_or(1);
    let job = state.db.create_job(project_id, body.kind, total).await?;
    let runner = state.runner.clone();
    let job_id = job.id;
    task::spawn(async move {
        if let Err(err) = runner.run_job(job_id).await {
            tracing::error!("job {job_id} runner error: {err}");
        }
    });
    Ok(Json(serde_json::to_value(job)?))
}

async fn list_jobs(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(
        state.db.list_jobs(project_id).await?,
    )?))
}

async fn list_wiki(
    State(state): State<SharedState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    Ok(Json(serde_json::to_value(
        state.db.list_wiki_datasets(project_id).await?,
    )?))
}

#[derive(Deserialize)]
struct SearchQuery {
    project_id: Uuid,
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    8
}

async fn search(
    State(state): State<SharedState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let mut embedder = Embedder::new().map_err(|e| AppError::Internal(e.to_string()))?;
    let embedding = embedder
        .embed_one(&query.q)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let results = state
        .vector
        .search(query.project_id, &embedding, query.limit)
        .await?;
    Ok(Json(serde_json::to_value(results)?))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<SharedState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: SharedState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.events.subscribe();
    let forward = task::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let text = match serde_json::to_string(&event) {
                        Ok(t) => t,
                        Err(_) => continue,
                    };
                    if sender.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    while let Some(Ok(msg)) = receiver.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }
    forward.abort();
}

#[derive(Debug)]
enum AppError {
    NotFound(&'static str),
    Internal(String),
    Db(yrt_db::DbError),
    Vector(yrt_vector::VectorError),
    Core(yrt_core::CoreError),
    Json(serde_json::Error),
}

impl From<yrt_db::DbError> for AppError {
    fn from(value: yrt_db::DbError) -> Self {
        Self::Db(value)
    }
}

impl From<yrt_vector::VectorError> for AppError {
    fn from(value: yrt_vector::VectorError) -> Self {
        Self::Vector(value)
    }
}

impl From<yrt_core::CoreError> for AppError {
    fn from(value: yrt_core::CoreError) -> Self {
        Self::Core(value)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match self {
            AppError::NotFound(entity) => (StatusCode::NOT_FOUND, entity.to_string()),
            AppError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg),
            AppError::Db(yrt_db::DbError::NotFound { entity, id }) => {
                (StatusCode::NOT_FOUND, format!("{entity} {id}"))
            }
            AppError::Db(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
            AppError::Vector(err) => (StatusCode::BAD_GATEWAY, err.to_string()),
            AppError::Core(err) => (StatusCode::BAD_REQUEST, err.to_string()),
            AppError::Json(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    use yrt_db::Database;
    use yrt_jobs::JobRunner;
    use yrt_transcribe::{TranscribeConfig, TranscribeEngine};
    use yrt_vector::VectorStore;
    use yrt_youtube::YoutubeClient;

    use crate::config::AppConfig;
    use crate::state::AppState;

    async fn test_app() -> Router {
        let db = Database::connect_in_memory().await.unwrap();
        let (events, _) = tokio::sync::broadcast::channel(8);
        let data_dir = tempfile::tempdir().unwrap().keep();
        let runner = JobRunner::new(
            db.clone(),
            YoutubeClient::new("/tmp/yt-dlp"),
            TranscribeEngine::new(TranscribeConfig::default_for_data_dir(&data_dir)),
            VectorStore::new("http://127.0.0.1:16333"),
            data_dir,
            events.clone(),
        );
        let state = Arc::new(AppState {
            db,
            vector: VectorStore::new("http://127.0.0.1:16333"),
            runner,
            events,
            config: AppConfig {
                bind_addr: "127.0.0.1:0".into(),
                data_dir: PathBuf::from("/tmp"),
                db_path: PathBuf::from("/tmp/yrt.db"),
                qdrant_url: "http://127.0.0.1:16333".into(),
                frontend_dist: PathBuf::from("frontend/dist"),
            },
        });
        router(state)
    }

    #[tokio::test]
    async fn creates_project_via_api() {
        let app = test_app().await;
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/projects")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"name":"Hearthstone Battlegrounds","description":"Meta guides"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
