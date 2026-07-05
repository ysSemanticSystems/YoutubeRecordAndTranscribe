use std::path::{Path, PathBuf};

/// Default local ASR model for July 2026: Whisper large-v3-turbo via whisper.cpp.
/// Near large-v3 accuracy with ~5-8x faster inference; Metal-accelerated on Apple Silicon.
pub const DEFAULT_MODEL_ID: &str = "whisper-large-v3-turbo";

#[derive(Debug, Clone)]
pub struct TranscribeConfig {
    pub model_path: PathBuf,
    pub whisper_cli: PathBuf,
    pub model_id: String,
    pub language: Option<String>,
    pub n_threads: i32,
}

impl TranscribeConfig {
    pub fn default_for_data_dir(data_dir: &Path) -> Self {
        Self {
            model_path: data_dir.join("models/ggml-large-v3-turbo.bin"),
            whisper_cli: data_dir.join("bin/whisper-cli"),
            model_id: DEFAULT_MODEL_ID.into(),
            language: None,
            n_threads: std::thread::available_parallelism()
                .map(|n| n.get() as i32)
                .unwrap_or(4),
        }
    }
}
