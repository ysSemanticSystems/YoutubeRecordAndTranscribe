use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};
use uuid::Uuid;

use crate::EmbedError;

pub const EMBEDDING_DIM: usize = 384;

pub struct Embedder {
    model: TextEmbedding,
}

impl Embedder {
    pub fn new() -> Result<Self, EmbedError> {
        let model = TextEmbedding::try_new(InitOptions::new(EmbeddingModel::AllMiniLML6V2))
            .map_err(|e| EmbedError::Failed(e.to_string()))?;
        Ok(Self { model })
    }

    pub fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedError> {
        self.model
            .embed(texts.to_vec(), None)
            .map_err(|e| EmbedError::Failed(e.to_string()))
    }

    pub fn embed_one(&mut self, text: &str) -> Result<Vec<f32>, EmbedError> {
        let mut out = self.embed(&[text.to_string()])?;
        out.pop().ok_or_else(|| EmbedError::Failed("empty embedding".into()))
    }
}

pub fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    if text.len() <= max_chars {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < text.len() {
        let end = (start + max_chars).min(text.len());
        let slice = &text[start..end];
        let boundary = slice.rfind(". ").map(|i| start + i + 2).unwrap_or(end);
        let next = if boundary <= start { end } else { boundary };
        chunks.push(text[start..next].trim().to_string());
        start = next;
    }
    chunks.retain(|c| !c.is_empty());
    chunks
}

pub fn chunk_id() -> Uuid {
    Uuid::new_v4()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_long_text() {
        let text = "Sentence one. ".repeat(100);
        let chunks = chunk_text(&text, 80);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.len() <= 80 || c.contains('.')));
    }
}
