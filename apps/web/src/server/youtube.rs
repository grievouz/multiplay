//! Turning a pasted link into a video.

use std::{sync::LazyLock, time::Duration};

use reqwest::{Client, StatusCode};
use serde::Deserialize;
use url::Url;

use crate::{api::ApiError, model::Trim};

/// A video that YouTube knows about, not stored yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVideo {
    pub youtube_id: String,
    pub title: String,
    pub trim: Trim,
}

#[derive(Debug, PartialEq, Eq)]
struct Link {
    youtube_id: String,
    trim: Trim,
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

fn parse_link(link: &str) -> Option<Link> {
    let link = link.trim();
    let url = if link.contains("://") {
        Url::parse(link).ok()?
    } else {
        Url::parse(&format!("https://{link}")).ok()?
    };
    let param = |names: &[&str]| {
        url.query_pairs().find(|(key, _)| names.contains(&key.as_ref())).map(|(_, value)| value.into_owned())
    };

    let host = url.host_str()?;
    let host = ["www.", "m.", "music."].iter().find_map(|prefix| host.strip_prefix(prefix)).unwrap_or(host);
    let mut path = url.path_segments()?;
    let youtube_id = match (host, path.next()?) {
        ("youtu.be", id) => id.to_owned(),
        ("youtube.com", "watch") => param(&["v"])?,
        ("youtube.com" | "youtube-nocookie.com", "embed" | "live" | "shorts" | "v") => {
            path.next()?.to_owned()
        }
        _ => return None,
    };
    let is_id_char = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if youtube_id.len() != 11 || !youtube_id.bytes().all(is_id_char) {
        return None;
    }

    let start = param(&["t", "start"]).and_then(|t| parse_offset(&t)).unwrap_or(0);
    let end = param(&["end"]).and_then(|t| parse_offset(&t)).filter(|&end| end > start);
    Some(Link { youtube_id, trim: Trim { start, end } })
}

/// YouTube's own notation: `90`, `90s`, `1h2m3s`.
fn parse_offset(value: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut digits = String::new();
    for c in value.chars() {
        let unit = match c {
            '0'..='9' => {
                digits.push(c);
                continue;
            }
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        let amount: u32 = std::mem::take(&mut digits).parse().ok()?;
        total = total.checked_add(amount.checked_mul(unit)?)?;
    }
    if digits.is_empty() {
        return Some(total);
    }
    total.checked_add(digits.parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "jfKfPfyJRdk";

    #[test]
    fn every_kind_of_link_works() {
        for link in [
            "https://www.youtube.com/watch?v=jfKfPfyJRdk",
            "https://www.youtube.com/watch?list=PL1&v=jfKfPfyJRdk&index=2",
            "https://m.youtube.com/watch?v=jfKfPfyJRdk",
            "https://music.youtube.com/watch?v=jfKfPfyJRdk",
            "https://youtu.be/jfKfPfyJRdk?si=abc",
            "https://www.youtube.com/live/jfKfPfyJRdk",
            "https://www.youtube.com/shorts/jfKfPfyJRdk",
            "https://www.youtube-nocookie.com/embed/jfKfPfyJRdk",
            "  youtube.com/watch?v=jfKfPfyJRdk  ",
        ] {
            let parsed = parse_link(link).unwrap_or_else(|| panic!("{link} should parse"));
            assert_eq!(parsed, Link { youtube_id: ID.into(), trim: Trim::default() }, "{link}");
        }
    }

    #[test]
    fn other_links_are_rejected() {
        for link in [
            "",
            "rain sounds",
            "https://vimeo.com/123",
            "https://youtube.com.evil.example/watch?v=jfKfPfyJRdk",
            "https://www.youtube.com/@somebody",
            "https://www.youtube.com/watch?v=short",
            "https://youtu.be/jfKfPfyJRd%22",
        ] {
            assert_eq!(parse_link(link), None, "{link}");
        }
    }

    #[test]
    fn times_come_from_the_link() {
        let trim = |query: &str| {
            let link = parse_link(&format!("https://youtu.be/{ID}?{query}"));
            link.map(|link| (link.trim.start, link.trim.end))
        };
        assert_eq!(trim("t=90"), Some((90, None)));
        assert_eq!(trim("t=1h2m3s"), Some((3723, None)));
        assert_eq!(trim("start=10&end=20"), Some((10, Some(20))));
        assert_eq!(trim("start=30&end=20"), Some((30, None)));
        assert_eq!(trim("t=soon"), Some((0, None)));
    }
}
