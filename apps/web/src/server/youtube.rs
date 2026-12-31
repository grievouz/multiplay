//! Turning a pasted link into a video.

use std::{sync::LazyLock, time::Duration};

use reqwest::{Client, StatusCode};
use serde::Deserialize;

use crate::{
    api::ApiError,
    model::{
        Trim,
        link::{Link, parse_link},
    },
};

/// A video that YouTube knows about, not stored yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVideo {
    pub youtube_id: String,
    pub title: String,
    pub trim: Trim,
}

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder().timeout(Duration::from_secs(5)).build().expect("static client configuration is valid")
});

/// Validates the link and looks up its title.
pub async fn resolve(link: &str) -> Result<NewVideo, ApiError> {
    let Link { youtube_id, trim } = parse_link(link).ok_or(ApiError::NotAYouTubeLink)?;
    let title = match fetch_title(&youtube_id).await {
        Ok(title) => title,
        // YouTube being slow or down is no reason to refuse a well-formed link.
        Err(LookupError::Unavailable(error)) => {
            tracing::warn!(%error, youtube_id, "title lookup failed");
            "YouTube video".to_owned()
        }
        Err(LookupError::Rejected(error)) => return Err(error),
    };
    Ok(NewVideo { youtube_id, title, trim })
}

enum LookupError {
    Rejected(ApiError),
    Unavailable(reqwest::Error),
}

impl From<reqwest::Error> for LookupError {
    fn from(error: reqwest::Error) -> Self {
        Self::Unavailable(error)
    }
}

async fn fetch_title(youtube_id: &str) -> Result<String, LookupError> {
    #[derive(Deserialize)]
    struct OEmbed {
        title: String,
    }

    let watch_url = format!("https://www.youtube.com/watch?v={youtube_id}");
    let response = CLIENT
        .get("https://www.youtube.com/oembed")
        .query(&[("format", "json"), ("url", &watch_url)])
        .send()
        .await?;

    match response.status() {
        StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => {
            Err(LookupError::Rejected(ApiError::VideoNotFound))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Err(LookupError::Rejected(ApiError::NotEmbeddable))
        }
        _ => Ok(response.error_for_status()?.json::<OEmbed>().await?.title),
    }
}
