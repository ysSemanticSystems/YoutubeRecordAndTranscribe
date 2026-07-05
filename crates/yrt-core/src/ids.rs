use serde::{Deserialize, Serialize};

use crate::CoreError;

/// Canonical 11-character YouTube video identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct YoutubeVideoId(String);

impl YoutubeVideoId {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, CoreError> {
        let value = value.as_ref().trim();
        if value.len() == 11 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            Ok(Self(value.to_string()))
        } else {
            Err(CoreError::InvalidVideoId(value.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// YouTube channel id (`UC…`) or handle-based slug resolved upstream.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct YoutubeChannelId(String);

impl YoutubeChannelId {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, CoreError> {
        let value = value.as_ref().trim();
        if value.is_empty() {
            return Err(CoreError::InvalidChannelId(value.to_string()));
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_video_id() {
        let id = YoutubeVideoId::parse("dQw4w9WgXcQ").unwrap();
        assert_eq!(id.as_str(), "dQw4w9WgXcQ");
    }

    #[test]
    fn rejects_short_video_id() {
        assert_eq!(
            YoutubeVideoId::parse("short").unwrap_err(),
            CoreError::InvalidVideoId("short".into())
        );
    }

    #[test]
    fn parses_channel_id() {
        let id = YoutubeChannelId::parse("UCxxxxxxxxxxxxxxxxxxxxxx").unwrap();
        assert!(!id.as_str().is_empty());
    }
}
