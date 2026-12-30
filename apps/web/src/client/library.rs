//! The visitor's mixes. Edits show up right away and are saved in the background.

use std::future::Future;

use leptos::{prelude::*, task::spawn_local};

use crate::{
    api::{self, ApiError, ApiResult},
    model::{Mix, Player, Trim, Video, clean_name},
};

const NEW_MIX: &str = "New mix";

#[derive(Debug, Clone, Copy)]
pub struct Library {
    mixes: RwSignal<Vec<Mix>>,
    /// Something that went wrong in the background.
    pub notice: RwSignal<Option<String>>,
}

fn find_player(mixes: &[Mix], id: i64) -> Option<&Player> {
    mixes.iter().flat_map(|mix| &mix.players).find(|player| player.id == id)
}

impl Library {
    pub fn new(mixes: Vec<Mix>) -> Self {
        Self { mixes: RwSignal::new(mixes), notice: RwSignal::new(None) }
    }

    /// Ids and names, in order.
    pub fn tabs(self) -> Vec<(i64, String)> {
        self.mixes.with(|mixes| mixes.iter().map(|mix| (mix.id, mix.name.clone())).collect())
    }

    pub fn player_ids(self, mix_id: i64) -> Vec<i64> {
        self.mixes.with(|mixes| {
            let mix = mixes.iter().find(|mix| mix.id == mix_id);
            mix.map(|mix| mix.players.iter().map(|player| player.id).collect()).unwrap_or_default()
        })
    }

    pub fn player(self, id: i64) -> Option<Player> {
        self.mixes.with(|mixes| find_player(mixes, id).cloned())
    }

    pub fn player_untracked(self, id: i64) -> Option<Player> {
        self.mixes.with_untracked(|mixes| find_player(mixes, id).cloned())
    }

    pub async fn create_mix(self) -> ApiResult<i64> {
        let mix = api::create_mix(NEW_MIX.to_owned()).await?;
        let id = mix.id;
        self.mixes.update(|mixes| mixes.push(mix));
        Ok(id)
    }

    /// Adds a player to the given mix, or to a new one for a first-time visitor.
    /// Returns the id of the player.
    pub async fn add_player(self, mix_id: Option<i64>, link: String) -> ApiResult<Option<i64>> {
        let Some(mix_id) = mix_id else {
            let mix = api::start_mix(NEW_MIX.to_owned(), link).await?;
            let id = mix.players.first().map(|player| player.id);
            self.mixes.update(|mixes| mixes.push(mix));
            return Ok(id);
        };
        let player = api::add_player(mix_id, link).await?;
        let id = player.id;
        self.mixes.update(|mixes| {
            if let Some(mix) = mixes.iter_mut().find(|mix| mix.id == mix_id) {
                mix.players.push(player);
            }
        });
        Ok(Some(id))
    }

    pub async fn add_video(self, player_id: i64, link: String) -> ApiResult {
        let video = api::add_video(player_id, link).await?;
        self.edit_player(player_id, |player| player.videos.push(video));
        Ok(())
    }

    pub fn rename_mix(self, id: i64, name: &str) {
        let Some(name) = clean_name(name) else { return };
        self.mixes.update(|mixes| {
            if let Some(mix) = mixes.iter_mut().find(|mix| mix.id == id) {
                mix.name.clone_from(&name);
            }
        });
        self.save(api::rename_mix(id, name));
    }

    pub fn delete_mix(self, id: i64) {
        self.mixes.update(|mixes| mixes.retain(|mix| mix.id != id));
        self.save(api::delete_mix(id));
    }

    pub fn rename_player(self, id: i64, name: &str) {
        let Some(name) = clean_name(name) else { return };
        self.edit_player(id, |player| player.name.clone_from(&name));
        self.save(api::rename_player(id, name));
    }

    pub fn set_shuffle(self, id: i64, shuffle: bool) {
        self.edit_player(id, |player| player.shuffle = shuffle);
        self.save(api::set_shuffle(id, shuffle));
    }

    pub fn delete_player(self, id: i64) {
        self.forget_player(id);
        self.save(api::delete_player(id));
    }

    pub fn delete_video(self, player_id: i64, id: i64) {
        let is_last = self.player_untracked(player_id).is_some_and(|player| player.videos.len() <= 1);
        if is_last {
            self.forget_player(player_id);
        } else {
            self.edit_player(player_id, |player| player.videos.retain(|video| video.id != id));
        }
        self.save(api::delete_video(id));
    }

    /// Only changes what is on screen, for use while dragging.
    pub fn preview_volume(self, id: i64, volume: u8) {
        self.edit_video(id, |video| video.volume = volume);
    }

    pub fn set_volume(self, id: i64, volume: u8) {
        self.preview_volume(id, volume);
        self.save(api::set_volume(id, volume));
    }

    /// Only changes what is on screen, for use while dragging.
    pub fn preview_trim(self, id: i64, trim: Trim) {
        self.edit_video(id, |video| video.trim = trim);
    }

    pub fn set_trim(self, id: i64, trim: Trim) {
        self.preview_trim(id, trim);
        self.save(api::set_trim(id, trim.start, trim.end));
    }

    pub fn set_duration(self, id: i64, secs: u32) {
        self.edit_video(id, |video| video.duration_secs = Some(secs));
        self.save(api::set_duration(id, secs));
    }

    fn forget_player(self, id: i64) {
        self.mixes.update(|mixes| {
            for mix in mixes {
                mix.players.retain(|player| player.id != id);
            }
        });
    }

    fn edit_player(self, id: i64, edit: impl FnOnce(&mut Player)) {
        self.mixes.update(|mixes| {
            let player = mixes.iter_mut().flat_map(|mix| &mut mix.players).find(|player| player.id == id);
            if let Some(player) = player {
                edit(player);
            }
        });
    }

    fn edit_video(self, id: i64, edit: impl FnOnce(&mut Video)) {
        self.mixes.update(|mixes| {
            let players = mixes.iter_mut().flat_map(|mix| &mut mix.players);
            if let Some(video) = players.flat_map(|player| &mut player.videos).find(|video| video.id == id) {
                edit(video);
            }
        });
    }

    /// If saving fails, says so and goes back to what the server has.
    fn save(self, request: impl Future<Output = ApiResult> + 'static) {
        spawn_local(async move {
            if let Err(error) = request.await {
                self.report(&error);
                if let Ok(mixes) = api::load_mixes().await {
                    self.mixes.set(mixes);
                }
            }
        });
    }

    pub fn report(self, error: &ApiError) {
        self.notice.set(Some(error.to_string()));
    }
}
