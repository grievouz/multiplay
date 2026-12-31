//! Playback. Each player on screen has a [`Channel`]; the [`Deck`] holds them all.

use std::time::Duration;

use leptos::{prelude::*, task::spawn_local};
use send_wrapper::SendWrapper;
use web_sys::HtmlElement;

use super::{
    embed::{Embed, Event, Loaded, Problem},
    library::Library,
};
use crate::model::{Edge, Player, Trim, Video, effective_volume};

const TICK: Duration = Duration::from_millis(250);
/// After a jump YouTube keeps reporting the old position for a moment.
const SETTLE_MS: f64 = 1000.0;
/// How much to play before a new end point, so you can hear where it cuts.
const END_PREVIEW_SECS: u32 = 3;
/// The shape of nearly every video, assumed until the player knows better.
const DEFAULT_ASPECT: f64 = 16.0 / 9.0;
const MASTER_KEY: &str = "multiplay:volume";

/// The panel that is open below a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Queue(i64),
    Trim(i64),
}

impl Panel {
    pub fn player_id(self) -> i64 {
        match self {
            Self::Queue(id) | Self::Trim(id) => id,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Deck {
    library: Library,
    channels: RwSignal<Vec<Channel>>,
    /// Scales every player. Kept in this browser: it depends on the speakers.
    pub master: RwSignal<u8>,
    pub panel: RwSignal<Option<Panel>>,
    /// The player that should start as soon as it is on the page.
    pub autoplay: StoredValue<Option<i64>>,
}

impl Deck {
    pub fn new(library: Library) -> Self {
        let deck = Self {
            library,
            channels: RwSignal::new(Vec::new()),
            master: RwSignal::new(100),
            panel: RwSignal::new(None),
            autoplay: StoredValue::new(None),
        };
        Effect::new(move |_| {
            let saved = storage().and_then(|storage| storage.get_item(MASTER_KEY).ok().flatten());
            if let Some(volume) = saved.and_then(|value| value.parse::<u8>().ok()) {
                deck.master.set(volume.min(100));
            }
            if let Ok(timer) = set_interval_with_handle(move || deck.tick(), TICK) {
                on_cleanup(move || timer.clear());
            }
        });
        deck
    }

    pub fn any_playing(self) -> bool {
        // Not short-circuiting, so that all of them are tracked.
        self.channels.with(|channels| channels.iter().filter(|channel| channel.playing.get()).count() > 0)
    }

    pub fn toggle_all(self) {
        let playing = untrack(|| self.any_playing());
        for channel in self.channels.get_untracked() {
            if playing { channel.pause() } else { channel.play() }
        }
    }

    pub fn restart_all(self) {
        for channel in self.channels.get_untracked() {
            channel.restart();
        }
    }

    pub fn save_master(self) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(MASTER_KEY, &self.master.get_untracked().to_string());
        }
    }

    fn tick(self) {
        for channel in self.channels.get_untracked() {
            channel.tick();
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// One player on screen, and the video from its queue that is up.
#[derive(Clone, Copy)]
pub struct Channel {
    deck: Deck,
    player_id: i64,
    /// Always empty on the server, where a page can be dropped on another
    /// thread than it was made on. `LocalStorage` would panic there.
    embed: StoredValue<Option<SendWrapper<Embed>>>,
    ready: RwSignal<bool>,
    settled_at: StoredValue<f64>,
    current_id: RwSignal<i64>,
    /// What the listener asked for, corrected by what YouTube reports.
    pub playing: RwSignal<bool>,
    pub position: RwSignal<f64>,
    pub live: RwSignal<bool>,
    /// Width of the current video divided by its height.
    pub aspect: RwSignal<f64>,
    pub problem: RwSignal<Option<Problem>>,
}

impl Channel {
    /// Creates the channel for the component that shows it, and ties it to
    /// that component's lifetime.
    pub fn new(deck: Deck, player: &Player) -> Self {
        let first = player.videos.first();
        let channel = Self {
            deck,
            player_id: player.id,
            embed: StoredValue::new(None),
            ready: RwSignal::new(false),
            settled_at: StoredValue::new(0.0),
            current_id: RwSignal::new(first.map_or(0, |video| video.id)),
            playing: RwSignal::new(false),
            position: RwSignal::new(first.map_or(0.0, |video| video.trim.start.into())),
            live: RwSignal::new(false),
            aspect: RwSignal::new(DEFAULT_ASPECT),
            problem: RwSignal::new(None),
        };

        let volume = Memo::new(move |_| {
            channel.current().map(|video| effective_volume(video.volume, deck.master.get()))
        });
        Effect::new(move |_| {
            if channel.ready.get()
                && let Some(volume) = volume.get()
            {
                channel.with_embed(|embed| embed.set_volume(volume));
            }
        });

        on_cleanup(move || {
            deck.channels
                .try_update(|channels| channels.retain(|other| other.player_id != channel.player_id));
            if let Some(embed) = channel.embed.try_update_value(Option::take).flatten() {
                embed.take().destroy();
            }
        });
        channel
    }

    /// Puts the YouTube player on the page.
    pub fn mount(self, host: HtmlElement) {
        self.deck.channels.update(|channels| channels.push(self));
        let autoplay = self.deck.autoplay.try_update_value(|id| id.take_if(|id| *id == self.player_id));
        if autoplay.flatten().is_some() {
            self.playing.set(true);
        }
        let Some(video) = self.current_untracked() else { return };
        spawn_local(async move {
            let embed =
                Embed::mount(host, &video.youtube_id, video.trim.start, move |event| self.on_event(event))
                    .await;
            match embed {
                Ok(embed) => {
                    // The player may have been removed while YouTube was loading.
                    let mut embed = Some(SendWrapper::new(embed));
                    self.embed.try_update_value(|slot| *slot = embed.take());
                    if let Some(orphan) = embed {
                        orphan.take().destroy();
                    }
                }
                Err(problem) => {
                    self.problem.try_set(Some(problem));
                    self.playing.try_set(false);
                }
            }
        });
    }

    pub fn current(self) -> Option<Video> {
        self.deck.library.player(self.player_id)?.video(self.current_id.get()).cloned()
    }

    pub fn current_untracked(self) -> Option<Video> {
        untrack(|| self.current())
    }

    pub fn play(self) {
        self.playing.set(true);
        self.with_embed(Embed::play);
    }

    pub fn pause(self) {
        self.playing.set(false);
        self.with_embed(Embed::pause);
    }

    pub fn toggle(self) {
        if self.playing.get_untracked() { self.pause() } else { self.play() }
    }

    pub fn restart(self) {
        if let Some(video) = self.current_untracked() {
            self.jump(video.trim.start, true);
            self.play();
        }
    }

    /// Switches to another video from the queue.
    pub fn select(self, video_id: i64, play: bool) {
        self.current_id.set(video_id);
        self.problem.set(None);
        self.live.set(false);
        self.playing.set(play);
        if let Some(video) = self.current_untracked() {
            self.moved_to(video.trim.start);
            self.with_embed(|embed| embed.load(&video.youtube_id, video.trim.start, play));
        }
    }

    /// Removes a video from the queue, moving on first if it is the current one.
    pub fn remove(self, video_id: i64) {
        let library = self.deck.library;
        if self.current_id.get_untracked() == video_id
            && let Some(player) = library.player_untracked(self.player_id)
            && player.videos.len() > 1
            && let Some(next) = player.next_after(video_id, js_sys::Math::random())
        {
            self.select(next, self.playing.get_untracked());
        }
        library.delete_video(self.player_id, video_id);
    }

    /// Moves an edge of the current video and jumps to it, so you hear the
    /// result. `done` is false while it is still being dragged.
    pub fn move_edge(self, edge: Edge, secs: u32, done: bool) {
        let Some(video) = self.current_untracked() else { return };
        let Some(duration) = video.duration_secs else { return };
        let trim = video.trim.with_edge(edge, secs, duration);
        self.set_trim(video.id, trim, done);
        let target = match edge {
            Edge::Start => trim.start,
            Edge::End => trim.end.unwrap_or(duration).saturating_sub(END_PREVIEW_SECS).max(trim.start),
        };
        self.jump(target, done);
    }

    /// Puts an edge where the video is right now.
    pub fn mark_edge(self, edge: Edge) {
        let Some(video) = self.current_untracked() else { return };
        let Some(duration) = video.duration_secs else { return };
        let position = self.position.get_untracked() as u32;
        self.set_trim(video.id, video.trim.with_edge(edge, position, duration), true);
    }

    pub fn clear_trim(self) {
        if let Some(video) = self.current_untracked() {
            self.set_trim(video.id, Trim::default(), true);
        }
    }

    fn set_trim(self, video_id: i64, trim: Trim, done: bool) {
        if done {
            self.deck.library.set_trim(video_id, trim);
        } else {
            self.deck.library.preview_trim(video_id, trim);
        }
    }

    fn jump(self, secs: u32, settled: bool) {
        self.moved_to(secs);
        self.with_embed(|embed| embed.seek(secs, settled));
    }

    fn moved_to(self, secs: u32) {
        self.position.set(secs.into());
        self.settled_at.set_value(js_sys::Date::now() + SETTLE_MS);
    }

    /// The video is over, or reached its end point.
    fn finish(self) {
        let Some(player) = self.deck.library.player_untracked(self.player_id) else { return };
        let current = self.current_id.get_untracked();
        // Stay on a video while it is being trimmed.
        let trimming = self.deck.panel.get_untracked() == Some(Panel::Trim(self.player_id));
        match player.next_after(current, js_sys::Math::random()) {
            Some(next) if next != current && !trimming => self.select(next, true),
            _ => self.restart(),
        }
    }

    fn on_event(self, event: Event) {
        // YouTube can still deliver an event while the player is going away.
        if self.playing.is_disposed() {
            return;
        }
        match event {
            Event::Ready => {
                self.ready.set(true);
                // The queue may have moved on while the player was loading.
                if let (Some(video), Some(loaded)) = (self.current_untracked(), self.loaded())
                    && video.youtube_id != loaded.youtube_id
                {
                    self.select(video.id, self.playing.get_untracked());
                } else if self.playing.get_untracked() {
                    self.play();
                }
            }
            Event::Playing => {
                self.playing.set(true);
                self.problem.set(None);
                self.with_embed(Embed::hide_subtitles);
            }
            Event::Paused | Event::AutoplayBlocked => self.playing.set(false),
            Event::Ended => self.finish(),
            Event::Failed(problem) => {
                self.problem.set(Some(problem));
                self.playing.set(false);
            }
        }
    }

    fn tick(self) {
        let Some(video) = self.current_untracked() else { return };
        let Some(loaded) = self.loaded() else { return };
        if loaded.youtube_id != video.youtube_id || js_sys::Date::now() < self.settled_at.get_value() {
            return;
        }
        if self.live.get_untracked() != loaded.live {
            self.live.set(loaded.live);
        }
        // Rounded to whole pixels, so it wobbles a little.
        if let Some(aspect) = loaded.aspect
            && (aspect / self.aspect.get_untracked() - 1.0).abs() > 0.02
        {
            self.aspect.set(aspect);
        }
        // For a live stream this would be the time since it began.
        if video.duration_secs.is_none()
            && !loaded.live
            && let Some(duration) = loaded.duration
        {
            self.deck.library.set_duration(video.id, duration as u32);
        }
        if let Some(position) =
            self.embed.with_value(|embed| embed.as_ref().and_then(|embed| embed.position()))
            && position != self.position.get_untracked()
        {
            self.position.set(position);
            if self.playing.get_untracked() && video.trim.is_past_end(position) {
                self.finish();
            }
        }
    }

    fn loaded(self) -> Option<Loaded> {
        if !self.ready.get_untracked() {
            return None;
        }
        self.embed.with_value(|embed| embed.as_ref().and_then(|embed| embed.loaded()))
    }

    fn with_embed(self, action: impl FnOnce(&Embed)) {
        if self.ready.get_untracked() {
            self.embed.with_value(|embed| {
                if let Some(embed) = embed {
                    action(embed);
                }
            });
        }
    }
}
