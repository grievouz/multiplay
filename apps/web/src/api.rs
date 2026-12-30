//! Server functions: the whole API between the browser and the server.

use leptos::{prelude::*, server_fn::codec::JsonEncoding};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{Mix, Player, Video};
#[cfg(feature = "ssr")]
use crate::{
    model::{Trim, clean_name},
    server::{db::Db, session::Visitor, youtube},
};

/// Errors are shown to people as they are, so they say what to do next.
#[derive(Debug, Clone, Error, Serialize, Deserialize)]
pub enum ApiError {
    #[error("That doesn’t look like a YouTube video link.")]
    NotAYouTubeLink,
    #[error("YouTube can’t find that video. Check the link.")]
    VideoNotFound,
    #[error("That video is private or can’t be played outside YouTube.")]
    NotEmbeddable,
    #[error("That’s gone. Reload the page to catch up.")]
    NotFound,
    #[error("That value isn’t valid.")]
    Invalid,
    #[error("Something went wrong on the server. Try again.")]
    Internal,
    #[error("Couldn’t reach the server. Check your connection and try again.")]
    Transport(ServerFnErrorErr),
}

impl FromServerFnError for ApiError {
    type Encoder = JsonEncoding;

    fn from_server_fn_error(error: ServerFnErrorErr) -> Self {
        Self::Transport(error)
    }
}

pub type ApiResult<T = ()> = Result<T, ApiError>;

#[cfg(feature = "ssr")]
async fn context() -> ApiResult<(Db, Visitor)> {
    let db = expect_context::<Db>();
    let axum::Extension(visitor) = leptos_axum::extract().await.map_err(|error| {
        tracing::error!(?error, "request has no visitor");
        ApiError::Internal
    })?;
    Ok((db, visitor))
}

/// A bad link is the visitor's mistake, so it shouldn't count as a server error.
#[cfg(feature = "ssr")]
async fn resolve(link: &str) -> ApiResult<youtube::NewVideo> {
    youtube::resolve(link).await.inspect_err(|_| {
        expect_context::<leptos_axum::ResponseOptions>()
            .set_status(axum::http::StatusCode::UNPROCESSABLE_ENTITY);
    })
}

#[server]
pub async fn load_mixes() -> ApiResult<Vec<Mix>> {
    let (db, visitor) = context().await?;
    db.mixes(&visitor).await
}

#[server]
pub async fn create_mix(name: String) -> ApiResult<Mix> {
    let (db, visitor) = context().await?;
    let name = clean_name(&name).ok_or(ApiError::Invalid)?;
    db.create_mix(&visitor, name).await
}

#[server]
pub async fn rename_mix(id: i64, name: String) -> ApiResult {
    let (db, visitor) = context().await?;
    let name = clean_name(&name).ok_or(ApiError::Invalid)?;
    db.rename_mix(&visitor, id, &name).await
}

#[server]
pub async fn delete_mix(id: i64) -> ApiResult {
    let (db, visitor) = context().await?;
    db.delete_mix(&visitor, id).await
}

/// Creates a mix that starts out with one player, for somebody who has none yet.
#[server]
pub async fn start_mix(name: String, link: String) -> ApiResult<Mix> {
    let (db, visitor) = context().await?;
    let name = clean_name(&name).ok_or(ApiError::Invalid)?;
    let video = resolve(&link).await?;
    db.start_mix(&visitor, name, &video).await
}

/// Creates a player for the linked video, named after it.
#[server]
pub async fn add_player(mix_id: i64, link: String) -> ApiResult<Player> {
    let (db, visitor) = context().await?;
    let video = resolve(&link).await?;
    db.add_player(&visitor, mix_id, &video).await
}

#[server]
pub async fn rename_player(id: i64, name: String) -> ApiResult {
    let (db, visitor) = context().await?;
    let name = clean_name(&name).ok_or(ApiError::Invalid)?;
    db.rename_player(&visitor, id, &name).await
}

#[server]
pub async fn set_shuffle(id: i64, shuffle: bool) -> ApiResult {
    let (db, visitor) = context().await?;
    db.set_shuffle(&visitor, id, shuffle).await
}

#[server]
pub async fn delete_player(id: i64) -> ApiResult {
    let (db, visitor) = context().await?;
    db.delete_player(&visitor, id).await
}

#[server]
pub async fn add_video(player_id: i64, link: String) -> ApiResult<Video> {
    let (db, visitor) = context().await?;
    let video = resolve(&link).await?;
    db.add_video(&visitor, player_id, &video).await
}

/// Also removes the player if this was its last video.
#[server]
pub async fn delete_video(id: i64) -> ApiResult {
    let (db, visitor) = context().await?;
    db.delete_video(&visitor, id).await
}

#[server]
pub async fn set_volume(id: i64, volume: u8) -> ApiResult {
    let (db, visitor) = context().await?;
    if volume > 100 {
        return Err(ApiError::Invalid);
    }
    db.set_volume(&visitor, id, volume).await
}

#[server]
pub async fn set_trim(id: i64, start: u32, end: Option<u32>) -> ApiResult {
    let (db, visitor) = context().await?;
    let trim = Trim { start, end };
    if !trim.is_valid() {
        return Err(ApiError::Invalid);
    }
    db.set_trim(&visitor, id, trim).await
}

#[server]
pub async fn set_duration(id: i64, secs: u32) -> ApiResult {
    let (db, visitor) = context().await?;
    if secs == 0 {
        return Err(ApiError::Invalid);
    }
    db.set_duration(&visitor, id, secs).await
}
