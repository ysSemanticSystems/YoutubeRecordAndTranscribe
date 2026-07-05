use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Deserialize;
use tokio::process::Command;
use yrt_core::TranscriptSegment;

use crate::config::TranscribeConfig;
use crate::TranscribeError;

#[derive(Debug, Clone, PartialEq)]
pub struct TranscribeResult {
    pub model: String,
    pub language: Option<String>,
    pub full_text: String,
    pub segments: Vec<TranscriptSegment>,
}

pub struct TranscribeEngine {
    config: TranscribeConfig,
}

impl TranscribeEngine {
    pub fn new(config: TranscribeConfig) -> Self {
        Self { config }
    }

    pub fn model_id(&self) -> &str {
        &self.config.model_id
    }

    pub fn transcribe_wav(&self, wav_path: &Path) -> Result<TranscribeResult, TranscribeError> {
        // Synchronous wrapper for job runner; blocks on whisper-cli subprocess.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| TranscribeError::Inference(e.to_string()))?;
        runtime.block_on(self.transcribe_wav_async(wav_path))
    }

    pub async fn transcribe_wav_async(&self, wav_path: &Path) -> Result<TranscribeResult, TranscribeError> {
        if !self.config.model_path.exists() {
            return Err(TranscribeError::ModelNotFound(
                self.config.model_path.display().to_string(),
            ));
        }
        if !self.config.whisper_cli.exists() {
            return Err(TranscribeError::CliNotFound(
                self.config.whisper_cli.display().to_string(),
            ));
        }

        let out_base = wav_path.with_extension("whisper");
        let out_json = format!("{}.json", out_base.display());

        let mut cmd = Command::new(&self.config.whisper_cli);
        cmd.arg("-m")
            .arg(&self.config.model_path)
            .arg("-f")
            .arg(wav_path)
            .arg("-oj")
            .arg("-of")
            .arg(&out_base)
            .arg("-t")
            .arg(self.config.n_threads.to_string())
            .arg("-np")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(lang) = &self.config.language {
            cmd.arg("-l").arg(lang);
        }

        let output = cmd.output().await?;
        if !output.status.success() {
            return Err(TranscribeError::Inference(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        let json_path = PathBuf::from(&out_json);
        let parsed = parse_whisper_json(&json_path)?;
        let _ = std::fs::remove_file(&json_path);

        Ok(TranscribeResult {
            model: self.config.model_id.clone(),
            language: self.config.language.clone(),
            full_text: parsed.full_text,
            segments: parsed.segments,
        })
    }
}

#[derive(Debug)]
struct ParsedWhisper {
    full_text: String,
    segments: Vec<TranscriptSegment>,
}

#[derive(Debug, Deserialize)]
struct WhisperJson {
    #[serde(default)]
    transcription: Vec<WhisperSegment>,
    #[serde(default)]
    segments: Vec<WhisperSegment>,
}

#[derive(Debug, Deserialize)]
struct WhisperSegment {
    #[serde(default)]
    offsets: WhisperOffsets,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Default, Deserialize)]
struct WhisperOffsets {
    #[serde(default)]
    from: f64,
    #[serde(default)]
    to: f64,
}

fn parse_whisper_json(path: &Path) -> Result<ParsedWhisper, TranscribeError> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| TranscribeError::Inference(format!("read json: {e}")))?;
    let doc: WhisperJson = serde_json::from_str(&raw)
        .map_err(|e| TranscribeError::Inference(format!("parse json: {e}")))?;
    let segments_src = if !doc.transcription.is_empty() {
        doc.transcription
    } else {
        doc.segments
    };
    let mut full_text = String::new();
    let mut segments = Vec::new();
    for seg in segments_src {
        let text = seg.text.trim();
        if text.is_empty() {
            continue;
        }
        if !full_text.is_empty() {
            full_text.push(' ');
        }
        full_text.push_str(text);
        segments.push(TranscriptSegment {
            start_ms: (seg.offsets.from * 1000.0) as u64,
            end_ms: (seg.offsets.to * 1000.0) as u64,
            text: text.to_string(),
        });
    }
    Ok(ParsedWhisper {
        full_text,
        segments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whisper_json_output() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        std::fs::write(
            &path,
            r#"{"transcription":[{"offsets":{"from":0.0,"to":1.2},"text":" Hello"}]}"#,
        )
        .unwrap();
        let parsed = parse_whisper_json(&path).unwrap();
        assert_eq!(parsed.full_text, "Hello");
        assert_eq!(parsed.segments.len(), 1);
    }
}
