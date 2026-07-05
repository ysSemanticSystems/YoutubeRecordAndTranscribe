use reqwest::Client;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use yrt_core::{KnowledgeChunk, KnowledgeSourceKind, SearchResult};
use yrt_embed::EMBEDDING_DIM;

use crate::VectorError;

#[derive(Clone)]
pub struct VectorStore {
    client: Client,
    base_url: String,
}

impl VectorStore {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    pub fn collection_name(project_id: Uuid) -> String {
        format!("project_{}", project_id.as_simple())
    }

    pub async fn ensure_collection(&self, project_id: Uuid) -> Result<(), VectorError> {
        let name = Self::collection_name(project_id);
        let url = format!("{}/collections/{}", self.base_url, name);
        let resp = self.client.get(&url).send().await?;
        if resp.status().is_success() {
            return Ok(());
        }
        let body = serde_json::json!({
            "vectors": {
                "size": EMBEDDING_DIM,
                "distance": "Cosine"
            }
        });
        let create_url = format!("{}/collections/{}", self.base_url, name);
        let resp = self
            .client
            .put(create_url)
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(VectorError::Request(resp.text().await.unwrap_or_default()));
        }
        Ok(())
    }

    pub async fn upsert_chunks(
        &self,
        project_id: Uuid,
        chunks: &[IndexedChunk],
    ) -> Result<(), VectorError> {
        if chunks.is_empty() {
            return Ok(());
        }
        self.ensure_collection(project_id).await?;
        let name = Self::collection_name(project_id);
        let points: Vec<PointUpsert> = chunks
            .iter()
            .map(|c| PointUpsert {
                id: c.chunk_id,
                vector: c.embedding.clone(),
                payload: ChunkPayload {
                    project_id: project_id.to_string(),
                    chunk_id: c.chunk_id.to_string(),
                    source_kind: source_kind_str(c.source_kind),
                    source_id: c.source_id.to_string(),
                    title: c.title.clone(),
                    content: c.content.clone(),
                    metadata: c.metadata.clone(),
                },
            })
            .collect();
        let url = format!("{}/collections/{}/points?wait=true", self.base_url, name);
        let body = serde_json::json!({ "points": points });
        let resp = self.client.put(url).json(&body).send().await?;
        if !resp.status().is_success() {
            return Err(VectorError::Request(resp.text().await.unwrap_or_default()));
        }
        Ok(())
    }

    pub async fn delete_by_source(
        &self,
        project_id: Uuid,
        source_id: Uuid,
    ) -> Result<(), VectorError> {
        let name = Self::collection_name(project_id);
        let url = format!("{}/collections/{}/points/delete?wait=true", self.base_url, name);
        let body = serde_json::json!({
            "filter": {
                "must": [{
                    "key": "source_id",
                    "match": { "value": source_id.to_string() }
                }]
            }
        });
        let resp = self.client.post(url).json(&body).send().await?;
        if !resp.status().is_success() && resp.status().as_u16() != 404 {
            return Err(VectorError::Request(resp.text().await.unwrap_or_default()));
        }
        Ok(())
    }

    pub async fn search(
        &self,
        project_id: Uuid,
        query_embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<SearchResult>, VectorError> {
        let name = Self::collection_name(project_id);
        let url = format!("{}/collections/{}/points/search", self.base_url, name);
        let body = serde_json::json!({
            "vector": query_embedding,
            "limit": limit,
            "with_payload": true
        });
        let resp = self.client.post(url).json(&body).send().await?;
        if !resp.status().is_success() {
            return Err(VectorError::Request(resp.text().await.unwrap_or_default()));
        }
        let parsed: SearchResponse = resp.json().await?;
        Ok(parsed
            .result
            .into_iter()
            .filter_map(|hit| {
                let p = hit.payload?;
                Some(SearchResult {
                    score: hit.score,
                    chunk: KnowledgeChunk {
                        id: Uuid::parse_str(&p.chunk_id).ok()?,
                        project_id,
                        source_kind: parse_source_kind(&p.source_kind),
                        source_id: Uuid::parse_str(&p.source_id).ok()?,
                        title: p.title,
                        content: p.content,
                        metadata: p.metadata,
                    },
                })
            })
            .collect())
    }

    pub async fn health(&self) -> Result<bool, VectorError> {
        let url = format!("{}/healthz", self.base_url);
        let resp = self.client.get(url).send().await?;
        Ok(resp.status().is_success())
    }
}

#[derive(Debug, Clone)]
pub struct IndexedChunk {
    pub chunk_id: Uuid,
    pub source_kind: KnowledgeSourceKind,
    pub source_id: Uuid,
    pub title: String,
    pub content: String,
    pub metadata: serde_json::Value,
    pub embedding: Vec<f32>,
}

#[derive(Serialize)]
struct PointUpsert {
    id: Uuid,
    vector: Vec<f32>,
    payload: ChunkPayload,
}

#[derive(Serialize, Deserialize)]
struct ChunkPayload {
    project_id: String,
    chunk_id: String,
    source_kind: String,
    source_id: String,
    title: String,
    content: String,
    metadata: serde_json::Value,
}

#[derive(Deserialize)]
struct SearchResponse {
    result: Vec<SearchHit>,
}

#[derive(Deserialize)]
struct SearchHit {
    score: f32,
    payload: Option<ChunkPayload>,
}

fn source_kind_str(kind: KnowledgeSourceKind) -> String {
    match kind {
        KnowledgeSourceKind::Transcription => "transcription".into(),
        KnowledgeSourceKind::Wiki => "wiki".into(),
    }
}

fn parse_source_kind(value: &str) -> KnowledgeSourceKind {
    match value {
        "wiki" => KnowledgeSourceKind::Wiki,
        _ => KnowledgeSourceKind::Transcription,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_name_is_stable() {
        let id = Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap();
        assert!(VectorStore::collection_name(id).starts_with("project_"));
    }
}
