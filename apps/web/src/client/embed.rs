//! A typed wrapper around the YouTube IFrame Player API.
//! <https://developers.google.com/youtube/iframe_api_reference>

use std::cell::OnceCell;

use js_sys::{Function, Object, Promise, Reflect};
use leptos::prelude::{document, window};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlElement;

/// `youtube-nocookie.com` players don't carry the viewer's YouTube session.
/// With it, YouTube applies its one-stream-per-account limit and pauses every
/// player but one, which would defeat the point of this app.
const HOST: &str = "https://www.youtube-nocookie.com";
const API_SCRIPT: &str = "https://www.youtube.com/iframe_api";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = YT, js_name = Player)]
    type YtPlayer;

    #[wasm_bindgen(constructor, js_namespace = YT, js_class = "Player", catch)]
    fn new(element: &HtmlElement, options: &Object) -> Result<YtPlayer, JsValue>;
    #[wasm_bindgen(method, js_name = playVideo)]
    fn play_video(this: &YtPlayer);
    #[wasm_bindgen(method, js_name = pauseVideo)]
    fn pause_video(this: &YtPlayer);
    #[wasm_bindgen(method, js_name = seekTo)]
    fn seek_to(this: &YtPlayer, seconds: f64, allow_seek_ahead: bool);
    #[wasm_bindgen(method, js_name = loadVideoById)]
    fn load_video_by_id(this: &YtPlayer, options: &Object);
    #[wasm_bindgen(method, js_name = cueVideoById)]
    fn cue_video_by_id(this: &YtPlayer, options: &Object);
    #[wasm_bindgen(method, js_name = setVolume)]
    fn set_volume(this: &YtPlayer, volume: u8);
    #[wasm_bindgen(method, js_name = unMute)]
    fn unmute(this: &YtPlayer);
    #[wasm_bindgen(method, js_name = getCurrentTime)]
    fn current_time(this: &YtPlayer) -> Option<f64>;
    #[wasm_bindgen(method, js_name = getDuration)]
    fn duration(this: &YtPlayer) -> Option<f64>;
    #[wasm_bindgen(method, js_name = getVideoData)]
    fn video_data(this: &YtPlayer) -> JsValue;
    #[wasm_bindgen(method, js_name = unloadModule, catch)]
    fn unload_module(this: &YtPlayer, name: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(method)]
    fn destroy(this: &YtPlayer);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Ready,
    Playing,
    Paused,
    Ended,
    AutoplayBlocked,
    Failed(Problem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    ApiUnavailable,
    Removed,
    NotEmbeddable,
    Unplayable,
}

impl Problem {
    pub fn message(self) -> &'static str {
        match self {
            Self::ApiUnavailable => "YouTube didn’t load. Check your connection or ad blocker, then reload.",
            Self::Removed => "This video was removed or made private.",
            Self::NotEmbeddable => "This video can’t be played outside YouTube.",
            Self::Unplayable => "YouTube couldn’t play this video.",
        }
    }
}

/// What the player knows about the video it has loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub youtube_id: String,
    pub live: bool,
    pub duration: Option<f64>,
    /// Width divided by height.
    pub aspect: Option<f64>,
}

/// A player on the page. It must not be used before it sent [`Event::Ready`].
pub struct Embed {
    player: YtPlayer,
    // Called by YouTube for as long as the player exists.
    _handlers: [Closure<dyn FnMut(JsValue)>; 4],
}

impl Embed {
    /// Puts a player inside `host`, showing the video but not playing it.
    pub async fn mount(
        host: HtmlElement,
        youtube_id: &str,
        start: u32,
        on_event: impl Fn(Event) + Clone + 'static,
    ) -> Result<Self, Problem> {
        JsFuture::from(load_api()).await.map_err(|_| Problem::ApiUnavailable)?;

        // YouTube replaces the element it is given, so give it one that the
        // framework doesn't know about.
        let target: HtmlElement =
            document().create_element("div").expect("div is a valid tag").unchecked_into();
        host.append_child(&target).map_err(|_| Problem::Unplayable)?;

        let handler = |map: fn(JsValue) -> Option<Event>| {
            let on_event = on_event.clone();
            Closure::new(move |event: JsValue| {
                let data = Reflect::get(&event, &"data".into()).unwrap_or_default();
                if let Some(event) = map(data) {
                    on_event(event);
                }
            })
        };
        let handlers: [Closure<dyn FnMut(JsValue)>; 4] = [
            handler(|_| Some(Event::Ready)),
            handler(|state| match state.as_f64()? as i32 {
                0 => Some(Event::Ended),
                1 => Some(Event::Playing),
                2 => Some(Event::Paused),
                _ => None,
            }),
            handler(|code| {
                Some(Event::Failed(match code.as_f64()? as i32 {
                    100 => Problem::Removed,
                    101 | 150 => Problem::NotEmbeddable,
                    _ => Problem::Unplayable,
                }))
            }),
            handler(|_| Some(Event::AutoplayBlocked)),
        ];
        let origin = window().location().origin().unwrap_or_default();
        let options = object(&[
            ("host", HOST.into()),
            ("width", "100%".into()),
            ("height", "100%".into()),
            ("videoId", youtube_id.into()),
            (
                "playerVars",
                object(&[
                    ("start", start.into()),
                    ("playsinline", 1.into()),
                    ("controls", 0.into()),
                    ("disablekb", 1.into()),
                    ("fs", 0.into()),
                    ("iv_load_policy", 3.into()),
                    ("rel", 0.into()),
                    ("origin", origin.into()),
                ])
                .into(),
            ),
            (
                "events",
                object(&[
                    ("onReady", handlers[0].as_ref().clone()),
                    ("onStateChange", handlers[1].as_ref().clone()),
                    ("onError", handlers[2].as_ref().clone()),
                    ("onAutoplayBlocked", handlers[3].as_ref().clone()),
                ])
                .into(),
            ),
        ]);
        let player = YtPlayer::new(&target, &options).map_err(|_| Problem::Unplayable)?;
        Ok(Self { player, _handlers: handlers })
    }

    pub fn play(&self) {
        self.player.play_video();
    }

    pub fn pause(&self) {
        self.player.pause_video();
    }

    /// `settled` is false while somebody is still dragging, which keeps
    /// YouTube from fetching every position along the way.
    pub fn seek(&self, seconds: u32, settled: bool) {
        self.player.seek_to(seconds.into(), settled);
    }

    pub fn load(&self, youtube_id: &str, start: u32, play: bool) {
        let options = object(&[("videoId", youtube_id.into()), ("startSeconds", start.into())]);
        if play {
            self.player.load_video_by_id(&options);
        } else {
            self.player.cue_video_by_id(&options);
        }
    }

    pub fn set_volume(&self, volume: u8) {
        self.player.set_volume(volume);
        if volume > 0 {
            self.player.unmute();
        }
    }

    /// YouTube can turn subtitles on by itself, and its button to turn them off
    /// is hidden. Undocumented, so it is fine if this stops working.
    pub fn hide_subtitles(&self) {
        let _ = self.player.unload_module("captions");
    }

    pub fn position(&self) -> Option<f64> {
        self.player.current_time()
    }

    pub fn loaded(&self) -> Option<Loaded> {
        // Undocumented but long-standing. If it ever goes away, the timeline in
        // the trim panel stops working and every video is taken for 16:9.
        let data = self.player.video_data();
        let field = |name: &str| Reflect::get(&data, &name.into()).ok();
        Some(Loaded {
            youtube_id: field("video_id")?.as_string()?,
            live: field("isLive")?.is_truthy(),
            duration: self.player.duration().filter(|&secs| secs >= 1.0),
            aspect: self.aspect(),
        })
    }

    fn aspect(&self) -> Option<f64> {
        let field = |object: &JsValue, name: &str| Reflect::get(object, &name.into()).ok();
        let rect = field(&field(&self.player, "playerInfo")?, "videoContentRect")?;
        let aspect = field(&rect, "width")?.as_f64()? / field(&rect, "height")?.as_f64()?;
        (aspect.is_finite() && aspect > 0.0).then_some(aspect)
    }

    pub fn destroy(self) {
        self.player.destroy();
    }
}

/// Loads YouTube's script once per page. The promise settles when it is ready.
fn load_api() -> Promise {
    thread_local! {
        static API: OnceCell<Promise> = const { OnceCell::new() };
    }
    let load = || {
        Promise::new(&mut |resolve: Function, reject: Function| {
            let script = document().create_element("script").expect("script is a valid tag");
            let _ = script.set_attribute("src", API_SCRIPT);
            let _ = script.add_event_listener_with_callback("error", &reject);
            let _ = Reflect::set(&window(), &"onYouTubeIframeAPIReady".into(), &resolve);
            if let Some(head) = document().head() {
                let _ = head.append_child(&script);
            }
        })
    };
    API.with(|api| api.get_or_init(load).clone())
}

fn object(entries: &[(&str, JsValue)]) -> Object {
    let object = Object::new();
    for (key, value) in entries {
        let _ = Reflect::set(&object, &(*key).into(), value);
    }
    object
}
