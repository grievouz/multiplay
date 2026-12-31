//! Your mixes and settings, kept in one JSON file.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use multiplay_core::{DEFAULT_VOLUME, Mix, Player, Trim, Video, clean_name};
use serde::{Deserialize, Serialize};

pub const SIDEBAR_WIDTH: u16 = 220;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    /// Whatever macOS is set to.
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Scales every player.
    pub master: u8,
    pub even_loudness: bool,
    pub theme: ThemeChoice,
    /// How wide the sidebar is.
    pub sidebar: u16,
    /// Look for a new yt-dlp every day.
    pub update_yt_dlp: bool,
    /// When that was last done, in seconds since 1970.
    pub yt_dlp_checked: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            master: 100,
            even_loudness: true,
            theme: ThemeChoice::Dark,
            sidebar: SIDEBAR_WIDTH,
            update_yt_dlp: true,
            yt_dlp_checked: 0,
        }
    }
}

/// A video that isn't in any queue yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVideo {
    pub youtube_id: String,
    pub title: String,
    pub trim: Trim,
    pub duration_secs: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub settings: Settings,
    mixes: Vec<Mix>,
    /// The mix that was open last.
    active: Option<i64>,
    last_id: i64,
    /// Measured loudness by YouTube id, so a video starts at the right level next time.
    loudness: BTreeMap<String, f32>,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    saved: String,
}

impl Library {
    /// Reads the file, or starts empty. A damaged file is put aside, not overwritten.
    pub fn open(path: &Path) -> Self {
        let mut library = match fs::read_to_string(path) {
            Ok(json) => serde_json::from_str(&json).unwrap_or_else(|error| {
                eprintln!("library: {error}");
                let _ = fs::rename(path, path.with_extension("damaged.json"));
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        path.clone_into(&mut library.path);
        library
    }

    /// Writes the file if anything changed. An interrupted write leaves the old one intact.
    pub fn save(&mut self) -> io::Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        if json == self.saved {
            return Ok(());
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.path.with_extension("new.json");
        fs::write(&new, &json)?;
        fs::rename(&new, &self.path)?;
        self.saved = json;
        Ok(())
    }

    fn new_id(&mut self) -> i64 {
        self.last_id += 1;
        self.last_id
    }

    pub fn mixes(&self) -> &[Mix] {
        &self.mixes
    }

    pub fn active(&self) -> Option<&Mix> {
        self.mixes.iter().find(|mix| Some(mix.id) == self.active).or(self.mixes.first())
    }

    pub fn open_mix(&mut self, id: i64) {
        self.active = Some(id);
    }

    pub fn create_mix(&mut self) -> i64 {
        let id = self.new_id();
        self.mixes.push(Mix { id, name: "New mix".into(), players: Vec::new() });
        id
    }

    pub fn rename_mix(&mut self, id: i64, name: &str) {
        if let (Some(mix), Some(name)) = (self.mixes.iter_mut().find(|mix| mix.id == id), clean_name(name)) {
            mix.name = name;
        }
    }

    pub fn delete_mix(&mut self, id: i64) {
        self.mixes.retain(|mix| mix.id != id);
    }

    pub fn player(&self, id: i64) -> Option<&Player> {
        self.mixes.iter().flat_map(|mix| &mix.players).find(|player| player.id == id)
    }

    fn player_mut(&mut self, id: i64) -> Option<&mut Player> {
        self.mixes.iter_mut().flat_map(|mix| &mut mix.players).find(|player| player.id == id)
    }

    pub fn video(&self, player_id: i64, id: i64) -> Option<&Video> {
        self.player(player_id)?.video(id)
    }

    fn new_video(&mut self, video: NewVideo) -> Video {
        Video {
            id: self.new_id(),
            youtube_id: video.youtube_id,
            title: video.title,
            volume: DEFAULT_VOLUME,
            trim: video.trim,
            duration_secs: video.duration_secs,
        }
    }

    /// Adds a player named after its first video. Without a mix, it starts one.
    pub fn add_player(&mut self, mix_id: Option<i64>, video: NewVideo) -> i64 {
        let mix_id = mix_id.filter(|id| self.mixes.iter().any(|mix| mix.id == *id));
        let mix_id = mix_id.unwrap_or_else(|| self.create_mix());
        let video = self.new_video(video);
        let id = self.new_id();
        let name = clean_name(&video.title).unwrap_or_else(|| "Untitled".into());
        if let Some(mix) = self.mixes.iter_mut().find(|mix| mix.id == mix_id) {
            mix.players.push(Player { id, name, shuffle: false, videos: vec![video] });
        }
        id
    }

    pub fn rename_player(&mut self, id: i64, name: &str) {
        if let (Some(player), Some(name)) = (self.player_mut(id), clean_name(name)) {
            player.name = name;
        }
    }

    pub fn set_shuffle(&mut self, id: i64, shuffle: bool) {
        if let Some(player) = self.player_mut(id) {
            player.shuffle = shuffle;
        }
    }

    pub fn delete_player(&mut self, id: i64) {
        for mix in &mut self.mixes {
            mix.players.retain(|player| player.id != id);
        }
    }

    pub fn add_video(&mut self, player_id: i64, video: NewVideo) {
        let video = self.new_video(video);
        if let Some(player) = self.player_mut(player_id) {
            player.videos.push(video);
        }
    }

    /// Also removes the player if this was its last video.
    pub fn delete_video(&mut self, player_id: i64, id: i64) {
        if let Some(player) = self.player_mut(player_id) {
            player.videos.retain(|video| video.id != id);
            if player.videos.is_empty() {
                self.delete_player(player_id);
            }
        }
    }

    pub fn edit_video(&mut self, player_id: i64, id: i64, edit: impl FnOnce(&mut Video)) {
        let player = self.player_mut(player_id);
        if let Some(video) = player.and_then(|player| player.videos.iter_mut().find(|video| video.id == id)) {
            edit(video);
        }
    }

    pub fn loudness(&self, youtube_id: &str) -> Option<f32> {
        self.loudness.get(youtube_id).copied()
    }

    pub fn set_loudness(&mut self, youtube_id: &str, lufs: f32) {
        // To a tenth, or the file would change all the time.
        self.loudness.insert(youtube_id.to_owned(), (lufs * 10.0).round() / 10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rain() -> NewVideo {
        NewVideo {
            youtube_id: "abc".into(),
            title: "Rain".into(),
            trim: Trim::default(),
            duration_secs: Some(60),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("multiplay-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn everything_survives_a_restart() -> io::Result<()> {
        let path = folder("restart").join("library.json");
        let mut library = Library::open(&path);
        let player = library.add_player(None, rain());
        library.add_video(player, NewVideo { title: "Storm".into(), ..rain() });
        let storm = library.player(player).map_or(0, |player| player.videos[1].id);
        library.edit_video(player, storm, |video| {
            video.volume = 80;
            video.trim = Trim { start: 5, end: Some(20) };
        });
        library.set_shuffle(player, true);
        library.rename_player(player, " Drizzle ");
        library.set_loudness("abc", -14.26);
        library.settings.theme = ThemeChoice::System;
        library.save()?;

        let reopened = Library::open(&path);
        assert_eq!(reopened.mixes(), library.mixes());
        assert_eq!(reopened.settings, library.settings);
        assert_eq!(reopened.loudness("abc"), Some(-14.3));
        assert_eq!(reopened.player(player).map(|player| player.name.as_str()), Some("Drizzle"));
        Ok(())
    }

    #[test]
    fn a_damaged_file_is_kept() -> io::Result<()> {
        let folder = folder("damaged");
        fs::create_dir_all(&folder)?;
        let path = folder.join("library.json");
        fs::write(&path, "{ nope")?;
        let mut library = Library::open(&path);
        assert!(library.mixes().is_empty());
        library.create_mix();
        library.save()?;
        assert_eq!(fs::read_to_string(folder.join("library.damaged.json"))?, "{ nope");
        Ok(())
    }

    #[test]
    fn the_last_video_takes_its_player_along() {
        let mut library = Library::default();
        let player = library.add_player(None, rain());
        let video = library.player(player).map_or(0, |player| player.videos[0].id);
        library.delete_video(player, video);
        assert!(library.player(player).is_none());
        assert_eq!(library.mixes().len(), 1);
    }

    #[test]
    fn ids_are_never_reused() {
        let mut library = Library::default();
        let first = library.create_mix();
        library.delete_mix(first);
        assert_ne!(library.create_mix(), first);
        assert_eq!(library.active().map(|mix| mix.name.as_str()), Some("New mix"));
    }
}
