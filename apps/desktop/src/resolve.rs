//! Asks yt-dlp where a video's picture and sound can be streamed from.

use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use serde::Deserialize;

/// H.264 because every Mac decodes it in hardware.
const FORMAT: &str = "bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/b[height<=720][vcodec^=avc1]/b[height<=720]";
/// YouTube's links stop working after about six hours.
const LIFETIME: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Debug, Clone)]
pub struct Source {
    pub title: String,
    pub video_url: String,
    /// `None` when the picture's stream has the sound as well.
    pub audio_url: Option<String>,
    pub width: usize,
    pub height: usize,
    /// `None` for live streams, which have no end.
    pub duration: Option<u32>,
    found: Instant,
}

impl Source {
    pub fn is_live(&self) -> bool {
        self.duration.is_none()
    }

    pub fn is_fresh(&self) -> bool {
        self.found.elapsed() < LIFETIME
    }
}

#[cfg(test)]
impl Source {
    /// A video file that claims to be `duration` seconds long.
    pub fn file(path: &str, duration: Option<u32>) -> Self {
        Self {
            title: path.into(),
            video_url: path.into(),
            audio_url: duration.map(|_| path.into()),
            width: 320,
            height: 180,
            duration,
            found: Instant::now(),
        }
    }
}

/// Errors are shown to people as they are.
pub fn resolve(yt_dlp: &Path, youtube_id: &str) -> Result<Source, String> {
    let mut command = Command::new(yt_dlp);
    command.args(["--no-warnings", "--no-playlist", "--no-config", "-J", "-f", FORMAT]);
    // Uses the YouTube login of a browser, such as `safari`. Off unless asked for.
    if let Ok(browser) = std::env::var("MULTIPLAY_BROWSER") {
        command.args(["--cookies-from-browser", &browser]);
    }
    let output = command
        .arg("--")
        .arg(format!("https://www.youtube.com/watch?v={youtube_id}"))
        .output()
        .map_err(|error| format!("yt-dlp didn’t start: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        eprintln!("yt-dlp: {}", message.trim());
        return Err(explain(&message).to_owned());
    }
    read(&output.stdout)
}

fn read(json: &[u8]) -> Result<Source, String> {
    #[derive(Deserialize)]
    struct Format {
        url: String,
        width: Option<usize>,
        height: Option<usize>,
    }
    #[derive(Deserialize)]
    struct Info {
        title: String,
        is_live: Option<bool>,
        duration: Option<f64>,
        url: Option<String>,
        width: Option<usize>,
        height: Option<usize>,
        requested_formats: Option<Vec<Format>>,
    }

    let unreadable = || "yt-dlp gave an answer that multiplay doesn’t understand.".to_owned();
    let info: Info = serde_json::from_slice(json).map_err(|_| unreadable())?;
    let (video_url, audio_url, width, height) = match (info.requested_formats.as_deref(), info.url) {
        (Some([video, audio]), _) => (video.url.clone(), Some(audio.url.clone()), video.width, video.height),
        (_, Some(url)) => (url, None, info.width, info.height),
        _ => return Err(unreadable()),
    };
    let live = info.is_live.unwrap_or(false);
    Ok(Source {
        title: if live { without_date(&info.title).to_owned() } else { info.title },
        video_url,
        audio_url,
        width: width.ok_or_else(unreadable)?,
        height: height.ok_or_else(unreadable)?,
        duration: info.duration.filter(|&secs| !live && secs >= 1.0).map(|secs| secs as u32),
        found: Instant::now(),
    })
}

/// yt-dlp adds the time to the titles of live streams, like ` 2026-12-31 14:44`.
fn without_date(title: &str) -> &str {
    const PATTERN: &str = " 0000-00-00 00:00";
    let cut = title.len().saturating_sub(PATTERN.len());
    match title.get(cut..) {
        Some(end) if end.len() == PATTERN.len() => {
            let is_date = end.bytes().zip(PATTERN.bytes()).all(|(byte, pattern)| match pattern {
                b'0' => byte.is_ascii_digit(),
                _ => byte == pattern,
            });
            if is_date { &title[..cut] } else { title }
        }
        _ => title,
    }
}

fn explain(message: &str) -> &'static str {
    let message = message.to_lowercase();
    let has = |text: &str| message.contains(text);
    if has("private video") {
        "This video is private."
    } else if has("confirm your age") {
        "This video is age-restricted, so it needs a YouTube login."
    } else if has("not a bot") {
        "YouTube wants proof that you’re not a bot. Try again later."
    } else if has("members-only") || has("join this channel") {
        "This video is for channel members only."
    } else if has("premieres in") || has("live event will begin") {
        "This video hasn’t started yet."
    } else if has("unavailable") || has("removed") || has("terminated") {
        "YouTube can’t find this video."
    } else if has("resolve host")
        || has("nodename")
        || has("timed out")
        || has("unreachable")
        || has("no route")
    {
        "Couldn’t reach YouTube. Check your connection."
    } else {
        "This video didn’t load. If that keeps happening, look for an update in the settings."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_separate_and_combined_streams() -> Result<(), String> {
        let separate = read(
            br#"{"title":"Rain","duration":213.4,"is_live":false,"requested_formats":[
                {"url":"https://v","width":1280,"height":720},{"url":"https://a"}]}"#,
        )?;
        assert_eq!((separate.duration, separate.audio_url.as_deref()), (Some(213), Some("https://a")));
        let live = read(
            br#"{"title":"Lofi","is_live":true,"duration":9,"url":"https://m","width":1280,"height":720}"#,
        )?;
        assert!(live.is_live() && live.audio_url.is_none());
        assert!(read(b"{}").is_err());
        Ok(())
    }

    #[test]
    fn live_titles_lose_their_date() {
        assert_eq!(without_date("lofi 🎄 radio 2026-12-31 14:44"), "lofi 🎄 radio");
        assert_eq!(without_date("New Year 2026-12-31"), "New Year 2026-12-31");
        assert_eq!(without_date("🎄"), "🎄");
    }

    #[test]
    fn known_problems_are_explained() {
        assert_eq!(explain("ERROR: [youtube] x: Private video. Sign in"), "This video is private.");
        assert_eq!(explain("ERROR: Video unavailable"), "YouTube can’t find this video.");
        assert!(explain("ERROR: something new").contains("update"));
    }
}
