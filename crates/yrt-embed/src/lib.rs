pub mod embedder;
pub mod error;

pub use embedder::{chunk_id, chunk_text, Embedder, EMBEDDING_DIM};
pub use error::EmbedError;
