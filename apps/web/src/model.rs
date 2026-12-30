//! Domain types shared by the server and the browser, and the rules that go with them.

use serde::{Deserialize, Serialize};

pub const MAX_NAME_LEN: usize = 80;
pub const DEFAULT_VOLUME: u8 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mix {
    pub id: i64,
    pub name: String,
    pub players: Vec<Player>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: i64,
    pub name: String,
    pub shuffle: bool,
    /// Never empty: a player is created with a video and removed with its last one.
    pub videos: Vec<Video>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Video {
    pub id: i64,
    pub youtube_id: String,
    pub title: String,
    pub volume: u8,
    #[cfg_attr(feature = "ssr", sqlx(flatten))]
    pub trim: Trim,
    pub duration_secs: Option<u32>,
}

/// The part of a video that plays. Invariant: `end`, when set, is after `start`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Trim {
    #[cfg_attr(feature = "ssr", sqlx(rename = "start_secs"))]
    pub start: u32,
    #[cfg_attr(feature = "ssr", sqlx(rename = "end_secs"))]
    pub end: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

impl Trim {
    pub fn is_valid(self) -> bool {
        self.end.is_none_or(|end| end > self.start)
    }

    pub fn is_full(self) -> bool {
        self == Self::default()
    }

    /// Moves one edge, keeping at least a second of video between the two.
    /// Dragging the end to the very end of the video clears it.
    pub fn with_edge(self, edge: Edge, secs: u32, duration: u32) -> Self {
        let duration = duration.max(1);
        let end = self.end.unwrap_or(duration).min(duration);
        match edge {
            Edge::Start => Self { start: secs.min(end.saturating_sub(1)), ..self },
            Edge::End => Self { end: (secs < duration).then(|| secs.max(self.start + 1)), ..self },
        }
    }

    pub fn is_past_end(self, position: f64) -> bool {
        self.end.is_some_and(|end| position >= f64::from(end))
    }
}

impl Player {
    pub fn video(&self, id: i64) -> Option<&Video> {
        self.videos.iter().find(|video| video.id == id)
    }

    /// The video to play after `current`. `random` is a number in `0.0..1.0`;
    /// shuffling never picks the same video twice in a row.
    pub fn next_after(&self, current: i64, random: f64) -> Option<i64> {
        let len = self.videos.len();
        let index = self.videos.iter().position(|video| video.id == current);
        let next = match index {
            None => 0,
            Some(index) if self.shuffle && len > 1 => {
                let skip = (random * (len - 1) as f64) as usize;
                (index + 1 + skip.min(len - 2)) % len
            }
            Some(index) => (index + 1) % len,
        };
        self.videos.get(next).map(|video| video.id)
    }
}

/// Maps the two linear sliders to the player's volume. Hearing is roughly
/// logarithmic, so without the curve everything interesting happens below 20.
pub fn effective_volume(video: u8, master: u8) -> u8 {
    const STEEPNESS: f64 = 4.0;
    let linear = f64::from(video.min(100)) / 100.0;
    let curved = (linear * STEEPNESS).exp_m1() / STEEPNESS.exp_m1();
    (curved * f64::from(master.min(100))).round() as u8
}

/// `75` → `1:15`, `3725` → `1:02:05`
pub fn format_time(secs: u32) -> String {
    let (hours, minutes, seconds) = (secs / 3600, secs / 60 % 60, secs % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Accepts `90`, `1:30` and `1:02:05`.
pub fn parse_time(input: &str) -> Option<u32> {
    let parts: Vec<u32> = input
        .trim()
        .split(':')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect::<Option<_>>()?;
    if parts.len() > 3 || parts.iter().skip(1).any(|&part| part >= 60) {
        return None;
    }
    parts.into_iter().try_fold(0u32, |total, part| total.checked_mul(60)?.checked_add(part))
}

/// Trims whitespace and caps the length. `None` if nothing is left.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(MAX_NAME_LEN).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(shuffle: bool, ids: &[i64]) -> Player {
        let videos = ids
            .iter()
            .map(|&id| Video {
                id,
                youtube_id: String::new(),
                title: String::new(),
                volume: DEFAULT_VOLUME,
                trim: Trim::default(),
                duration_secs: None,
            })
            .collect();
        Player { id: 1, name: String::new(), shuffle, videos }
    }

    #[test]
    fn times_round_trip() {
        for (secs, text) in [(0, "0:00"), (75, "1:15"), (3725, "1:02:05"), (36000, "10:00:00")] {
            assert_eq!(format_time(secs), text);
            assert_eq!(parse_time(text), Some(secs));
        }
        assert_eq!(parse_time(" 90 "), Some(90));
    }

    #[test]
    fn nonsense_times_are_rejected() {
        for text in ["", "abc", "1:75", "1:2:3:4", "-5", "+5", "1:", "99999999999"] {
            assert_eq!(parse_time(text), None, "{text:?}");
        }
    }

    #[test]
    fn trim_edges_cannot_cross() {
        let trim = Trim { start: 10, end: Some(20) };
        assert_eq!(trim.with_edge(Edge::Start, 50, 100).start, 19);
        assert_eq!(trim.with_edge(Edge::End, 5, 100).end, Some(11));
        assert_eq!(trim.with_edge(Edge::End, 100, 100).end, None);
        assert_eq!(Trim::default().with_edge(Edge::Start, 500, 100).start, 99);
    }

    #[test]
    fn queue_wraps_in_order() {
        let player = player(false, &[1, 2, 3]);
        assert_eq!(player.next_after(1, 0.9), Some(2));
        assert_eq!(player.next_after(3, 0.9), Some(1));
        assert_eq!(player.next_after(99, 0.9), Some(1));
    }

    #[test]
    fn shuffle_never_repeats() {
        let many = player(true, &[1, 2, 3]);
        for random in [0.0, 0.4, 0.6, 0.999_999] {
            assert_ne!(many.next_after(2, random), Some(2));
        }
        assert_eq!(player(true, &[7]).next_after(7, 0.5), Some(7));
    }

    #[test]
    fn volume_is_curved_and_scaled() {
        assert_eq!(effective_volume(0, 100), 0);
        assert_eq!(effective_volume(100, 100), 100);
        assert_eq!(effective_volume(100, 40), 40);
        assert!(effective_volume(50, 100) < 20);
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Rain "), Some("Rain".into()));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"x".repeat(200)).map(|n| n.len()), Some(MAX_NAME_LEN));
    }
}
