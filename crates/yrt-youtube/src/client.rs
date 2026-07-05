use std::path::{Path, PathBuf};
use std::process::Stdio;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use tokio::process::Command;
use yrt_core::{YoutubeChannelId, YoutubeVideoId};

use crate::YoutubeError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelVideo {
    pub youtube_video_id: YoutubeVideoId,
    pub title: String,
    pub published_at: Option<DateTime<Utc>>,
    pub duration_secs: Option<u32>,
}

#[derive(Clone)]
pub struct YoutubeClient {
    yt_dlp: PathBuf,
}

impl YoutubeClient {
    pub fn new(yt_dlp_path: impl Into<PathBuf>) -> Self {
        Self {
            yt_dlp: yt_dlp_path.into(),
        }
    }

    pub fn from_path_in_env() -> Result<Self, YoutubeError> {
        let path = which_yt_dlp()?;
        Ok(Self::new(path))
    }

    pub async fn list_channel_videos(
        &self,
        channel: &YoutubeChannelId,
        channel_url: &str,
        limit: Option<u32>,
    ) -> Result<Vec<ChannelVideo>, YoutubeError> {
        let mut args = vec![
            "--flat-playlist".to_string(),
            "--dump-single-json".to_string(),
            "--no-download".to_string(),
            "--no-warnings".to_string(),
            channel_url.to_string(),
        ];
        if let Some(limit) = limit {
            args.insert(0, format!("--playlist-end={limit}"));
        }
        let output = self.run_yt_dlp(&args).await?;
        parse_flat_playlist(&output, channel)
    }

    /// Download audio only. Explicitly disables all subtitle/caption extraction.
    pub async fn download_audio(
        &self,
        video_id: &YoutubeVideoId,
        output_dir: &Path,
    ) -> Result<PathBuf, YoutubeError> {
        std::fs::create_dir_all(output_dir)?;
        let url = format!("https://www.youtube.com/watch?v={}", video_id.as_str());
        let output_template = output_dir
            .join(format!("{}.%(ext)s", video_id.as_str()))
            .to_string_lossy()
            .to_string();

        let args = vec![
            "--no-write-subs".to_string(),
            "--no-write-auto-subs".to_string(),
            "-f".to_string(),
            "bestaudio/best".to_string(),
            "-x".to_string(),
            "--audio-format".to_string(),
            "wav".to_string(),
            "--audio-quality".to_string(),
            "0".to_string(),
            "-o".to_string(),
            output_template,
            url,
        ];

        self.run_yt_dlp(&args).await?;
        let wav_path = output_dir.join(format!("{}.wav", video_id.as_str()));
        if wav_path.exists() {
            return Ok(wav_path);
        }
        // yt-dlp may emit a different extension before post-processing
        let mut entries = std::fs::read_dir(output_dir)?;
        while let Some(entry) = entries.next() {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(video_id.as_str()) && name.ends_with(".wav") {
                return Ok(entry.path());
            }
        }
        Err(YoutubeError::Parse(format!(
            "audio file not found for {}",
            video_id.as_str()
        )))
    }

    async fn run_yt_dlp(&self, args: &[String]) -> Result<String, YoutubeError> {
        if !self.yt_dlp.exists() {
            return Err(YoutubeError::YtDlpNotFound(
                self.yt_dlp.display().to_string(),
            ));
        }
        let output = Command::new(&self.yt_dlp)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await?;
        if !output.status.success() {
            return Err(YoutubeError::CommandFailed {
                stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}

fn which_yt_dlp() -> Result<PathBuf, YoutubeError> {
    let candidates = [
        dirs::home_dir()
            .map(|h| h.join(".local/bin/yt-dlp"))
            .unwrap_or_default(),
        PathBuf::from("/opt/homebrew/bin/yt-dlp"),
        PathBuf::from("/usr/local/bin/yt-dlp"),
    ];
    for path in candidates {
        if path.exists() {
            return Ok(path);
        }
    }
    if let Ok(path) = std::env::var("YRT_YT_DLP") {
        return Ok(PathBuf::from(path));
    }
    Err(YoutubeError::YtDlpNotFound(
        "yt-dlp not found in PATH or ~/.local/bin".into(),
    ))
}

#[derive(Debug, Deserialize)]
struct FlatEntry {
    id: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    upload_date: Option<String>,
    entries: Option<Vec<FlatEntry>>,
}

fn parse_flat_playlist(json: &str, _channel: &YoutubeChannelId) -> Result<Vec<ChannelVideo>, YoutubeError> {
    let root: FlatEntry = serde_json::from_str(json)
        .map_err(|e| YoutubeError::Parse(e.to_string()))?;
    let mut videos = Vec::new();
    collect_entries(&root, &mut videos)?;
    Ok(videos)
}

fn collect_entries(entry: &FlatEntry, out: &mut Vec<ChannelVideo>) -> Result<(), YoutubeError> {
    if let Some(entries) = &entry.entries {
        for child in entries {
            collect_entries(child, out)?;
        }
    }
    if let Some(id) = &entry.id {
        if id.len() == 11 {
            let published_at = entry
                .upload_date
                .as_ref()
                .and_then(|d| parse_upload_date(d));
            out.push(ChannelVideo {
                youtube_video_id: YoutubeVideoId::parse(id)?,
                title: entry.title.clone().unwrap_or_else(|| id.clone()),
                published_at,
                duration_secs: entry.duration.map(|d| d.round() as u32),
            });
        }
    }
    Ok(())
}

fn parse_upload_date(value: &str) -> Option<DateTime<Utc>> {
    chrono::NaiveDate::parse_from_str(value, "%Y%m%d")
        .ok()
        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upload_date() {
        let dt = parse_upload_date("20240315").unwrap();
        assert_eq!(dt.format("%Y-%m-%d").to_string(), "2024-03-15");
    }

    #[test]
    fn parses_nested_flat_playlist() {
        let json = r#"{
            "entries": [
                {"id": "abcdefghijk", "title": "Guide to Pirates", "duration": 600.0, "upload_date": "20240101"}
            ]
        }"#;
        let channel = YoutubeChannelId::parse("UCtest").unwrap();
        let videos = parse_flat_playlist(json, &channel).unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].title, "Guide to Pirates");
        assert_eq!(videos[0].duration_secs, Some(600));
    }
}
