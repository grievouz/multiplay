//! SQLite storage. Every query is scoped to the visitor, so somebody else's
//! rows behave exactly like rows that don't exist.

use std::{collections::HashMap, str::FromStr, time::Duration};

use sqlx::{
    FromRow, SqliteConnection, SqlitePool,
    sqlite::{
        SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteQueryResult, SqliteSynchronous,
    },
};

use super::{session::Visitor, youtube::NewVideo};
use crate::{
    api::{ApiError, ApiResult},
    model::{DEFAULT_VOLUME, Mix, Player, Trim, Video, clean_name},
};

#[derive(Debug, Clone)]
pub struct Db(SqlitePool);

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            error => {
                tracing::error!(%error, "database error");
                Self::Internal
            }
        }
    }
}

/// For writes to a single row: no row means it isn't there, or isn't yours.
fn expect_row(result: SqliteQueryResult) -> ApiResult {
    if result.rows_affected() == 0 { Err(ApiError::NotFound) } else { Ok(()) }
}

impl Db {
    /// Opens the database, creating the file and its tables when needed.
    pub async fn open(url: &str) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));
        Self::with_pool(SqlitePoolOptions::new().connect_with(options).await?).await
    }

    async fn with_pool(pool: SqlitePool) -> Result<Self, sqlx::Error> {
        sqlx::migrate!().run(&pool).await?;
        Ok(Self(pool))
    }

    pub async fn close(&self) {
        self.0.close().await;
    }

    pub async fn mixes(&self, visitor: &Visitor) -> ApiResult<Vec<Mix>> {
        #[derive(FromRow)]
        struct MixRow {
            id: i64,
            name: String,
        }
        #[derive(FromRow)]
        struct PlayerRow {
            id: i64,
            mix_id: i64,
            name: String,
            shuffle: bool,
        }
        #[derive(FromRow)]
        struct VideoRow {
            player_id: i64,
            #[sqlx(flatten)]
            video: Video,
        }

        // One transaction, so the three reads see the same state.
        let mut tx = self.0.begin().await?;
        let mixes: Vec<MixRow> = sqlx::query_as("SELECT id, name FROM mixes WHERE owner_id = ? ORDER BY id")
            .bind(visitor.as_str())
            .fetch_all(&mut *tx)
            .await?;
        let players: Vec<PlayerRow> = sqlx::query_as(
            "SELECT players.id, mix_id, players.name, shuffle
             FROM players JOIN mixes ON mixes.id = mix_id
             WHERE owner_id = ? ORDER BY players.id",
        )
        .bind(visitor.as_str())
        .fetch_all(&mut *tx)
        .await?;
        let videos: Vec<VideoRow> = sqlx::query_as(
            "SELECT player_id, videos.id, youtube_id, title, volume, start_secs, end_secs, duration_secs
             FROM videos
             JOIN players ON players.id = player_id
             JOIN mixes ON mixes.id = mix_id
             WHERE owner_id = ? ORDER BY videos.id",
        )
        .bind(visitor.as_str())
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut videos_of: HashMap<i64, Vec<Video>> = HashMap::new();
        for row in videos {
            videos_of.entry(row.player_id).or_default().push(row.video);
        }
        let mut players_of: HashMap<i64, Vec<Player>> = HashMap::new();
        for PlayerRow { id, mix_id, name, shuffle } in players {
            let videos = videos_of.remove(&id).unwrap_or_default();
            players_of.entry(mix_id).or_default().push(Player { id, name, shuffle, videos });
        }
        Ok(mixes
            .into_iter()
            .map(|MixRow { id, name }| Mix { id, name, players: players_of.remove(&id).unwrap_or_default() })
            .collect())
    }

    pub async fn create_mix(&self, visitor: &Visitor, name: String) -> ApiResult<Mix> {
        insert_mix(&mut *self.0.acquire().await?, visitor, name).await
    }

    /// Creates a mix with its first player, or nothing at all.
    pub async fn start_mix(&self, visitor: &Visitor, name: String, video: &NewVideo) -> ApiResult<Mix> {
        let mut tx = self.0.begin().await?;
        let mut mix = insert_mix(&mut tx, visitor, name).await?;
        mix.players.push(insert_player(&mut tx, visitor, mix.id, video).await?);
        tx.commit().await?;
        Ok(mix)
    }

    pub async fn rename_mix(&self, visitor: &Visitor, id: i64, name: &str) -> ApiResult {
        let result = sqlx::query("UPDATE mixes SET name = ? WHERE id = ? AND owner_id = ?")
            .bind(name)
            .bind(id)
            .bind(visitor.as_str())
            .execute(&self.0)
            .await?;
        expect_row(result)
    }

    pub async fn delete_mix(&self, visitor: &Visitor, id: i64) -> ApiResult {
        let result = sqlx::query("DELETE FROM mixes WHERE id = ? AND owner_id = ?")
            .bind(id)
            .bind(visitor.as_str())
            .execute(&self.0)
            .await?;
        expect_row(result)
    }

    pub async fn add_player(&self, visitor: &Visitor, mix_id: i64, video: &NewVideo) -> ApiResult<Player> {
        let mut tx = self.0.begin().await?;
        let player = insert_player(&mut tx, visitor, mix_id, video).await?;
        tx.commit().await?;
        Ok(player)
    }

    pub async fn rename_player(&self, visitor: &Visitor, id: i64, name: &str) -> ApiResult {
        let result = sqlx::query(
            "UPDATE players SET name = ?
             WHERE id = ? AND mix_id IN (SELECT id FROM mixes WHERE owner_id = ?)",
        )
        .bind(name)
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }

    pub async fn set_shuffle(&self, visitor: &Visitor, id: i64, shuffle: bool) -> ApiResult {
        let result = sqlx::query(
            "UPDATE players SET shuffle = ?
             WHERE id = ? AND mix_id IN (SELECT id FROM mixes WHERE owner_id = ?)",
        )
        .bind(shuffle)
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }

    pub async fn delete_player(&self, visitor: &Visitor, id: i64) -> ApiResult {
        let result = sqlx::query(
            "DELETE FROM players
             WHERE id = ? AND mix_id IN (SELECT id FROM mixes WHERE owner_id = ?)",
        )
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }

    pub async fn add_video(&self, visitor: &Visitor, player_id: i64, video: &NewVideo) -> ApiResult<Video> {
        let mut connection = self.0.acquire().await?;
        insert_video(&mut connection, visitor, player_id, video).await
    }

    pub async fn delete_video(&self, visitor: &Visitor, id: i64) -> ApiResult {
        let mut tx = self.0.begin().await?;
        let player_id: i64 = sqlx::query_scalar(
            "DELETE FROM videos
             WHERE id = ? AND player_id IN (
                 SELECT players.id FROM players JOIN mixes ON mixes.id = mix_id WHERE owner_id = ?
             )
             RETURNING player_id",
        )
        .bind(id)
        .bind(visitor.as_str())
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM players
             WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM videos WHERE player_id = ?1)",
        )
        .bind(player_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn set_volume(&self, visitor: &Visitor, id: i64, volume: u8) -> ApiResult {
        let result = sqlx::query(
            "UPDATE videos SET volume = ?
             WHERE id = ? AND player_id IN (
                 SELECT players.id FROM players JOIN mixes ON mixes.id = mix_id WHERE owner_id = ?
             )",
        )
        .bind(volume)
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }

    pub async fn set_trim(&self, visitor: &Visitor, id: i64, trim: Trim) -> ApiResult {
        let result = sqlx::query(
            "UPDATE videos SET start_secs = ?, end_secs = ?
             WHERE id = ? AND player_id IN (
                 SELECT players.id FROM players JOIN mixes ON mixes.id = mix_id WHERE owner_id = ?
             )",
        )
        .bind(trim.start)
        .bind(trim.end)
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }

    pub async fn set_duration(&self, visitor: &Visitor, id: i64, secs: u32) -> ApiResult {
        let result = sqlx::query(
            "UPDATE videos SET duration_secs = ?
             WHERE id = ? AND player_id IN (
                 SELECT players.id FROM players JOIN mixes ON mixes.id = mix_id WHERE owner_id = ?
             )",
        )
        .bind(secs)
        .bind(id)
        .bind(visitor.as_str())
        .execute(&self.0)
        .await?;
        expect_row(result)
    }
}

async fn insert_mix(connection: &mut SqliteConnection, visitor: &Visitor, name: String) -> ApiResult<Mix> {
    let id = sqlx::query_scalar("INSERT INTO mixes (owner_id, name) VALUES (?, ?) RETURNING id")
        .bind(visitor.as_str())
        .bind(&name)
        .fetch_one(connection)
        .await?;
    Ok(Mix { id, name, players: Vec::new() })
}

/// Run this in a transaction: it inserts the player and its first video.
async fn insert_player(
    connection: &mut SqliteConnection,
    visitor: &Visitor,
    mix_id: i64,
    video: &NewVideo,
) -> ApiResult<Player> {
    let name = clean_name(&video.title).unwrap_or_else(|| "Untitled".to_owned());
    let id = sqlx::query_scalar(
        "INSERT INTO players (mix_id, name)
         SELECT id, ? FROM mixes WHERE id = ? AND owner_id = ?
         RETURNING id",
    )
    .bind(&name)
    .bind(mix_id)
    .bind(visitor.as_str())
    .fetch_one(&mut *connection)
    .await?;
    let video = insert_video(connection, visitor, id, video).await?;
    Ok(Player { id, name, shuffle: false, videos: vec![video] })
}

async fn insert_video(
    connection: &mut SqliteConnection,
    visitor: &Visitor,
    player_id: i64,
    video: &NewVideo,
) -> ApiResult<Video> {
    let id = sqlx::query_scalar(
        "INSERT INTO videos (player_id, youtube_id, title, volume, start_secs, end_secs)
         SELECT players.id, ?, ?, ?, ?, ?
         FROM players JOIN mixes ON mixes.id = mix_id
         WHERE players.id = ? AND owner_id = ?
         RETURNING id",
    )
    .bind(&video.youtube_id)
    .bind(&video.title)
    .bind(DEFAULT_VOLUME)
    .bind(video.trim.start)
    .bind(video.trim.end)
    .bind(player_id)
    .bind(visitor.as_str())
    .fetch_one(connection)
    .await?;
    Ok(Video {
        id,
        youtube_id: video.youtube_id.clone(),
        title: video.title.clone(),
        volume: DEFAULT_VOLUME,
        trim: video.trim,
        duration_secs: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rain() -> NewVideo {
        NewVideo {
            youtube_id: "jfKfPfyJRdk".into(),
            title: "Rain".into(),
            trim: Trim { start: 12, end: None },
        }
    }

    #[sqlx::test(migrations = false)]
    async fn stores_and_loads_a_mix(pool: SqlitePool) -> ApiResult {
        let db = Db::with_pool(pool).await?;
        let me = Visitor::new();
        let mix = db.create_mix(&me, "Rainy night".into()).await?;
        let player = db.add_player(&me, mix.id, &rain()).await?;
        let second = db.add_video(&me, player.id, &rain()).await?;

        let trim = Trim { start: 5, end: Some(60) };
        db.set_volume(&me, second.id, 80).await?;
        db.set_trim(&me, second.id, trim).await?;
        db.set_duration(&me, second.id, 90).await?;
        db.set_shuffle(&me, player.id, true).await?;
        db.rename_player(&me, player.id, "Drizzle").await?;
        db.rename_mix(&me, mix.id, "Storm").await?;

        let first = player.videos[0].clone();
        let second = Video { volume: 80, trim, duration_secs: Some(90), ..second };
        let expected = Mix {
            id: mix.id,
            name: "Storm".into(),
            players: vec![Player {
                id: player.id,
                name: "Drizzle".into(),
                shuffle: true,
                videos: vec![first, second],
            }],
        };
        assert_eq!(db.mixes(&me).await?, [expected]);
        Ok(())
    }

    #[sqlx::test(migrations = false)]
    async fn the_last_video_takes_its_player_along(pool: SqlitePool) -> ApiResult {
        let db = Db::with_pool(pool).await?;
        let me = Visitor::new();
        let mix = db.create_mix(&me, "Mix".into()).await?;
        let player = db.add_player(&me, mix.id, &rain()).await?;
        let second = db.add_video(&me, player.id, &rain()).await?;

        db.delete_video(&me, second.id).await?;
        assert_eq!(db.mixes(&me).await?[0].players.len(), 1);
        db.delete_video(&me, player.videos[0].id).await?;
        assert!(db.mixes(&me).await?[0].players.is_empty());
        Ok(())
    }

    #[sqlx::test(migrations = false)]
    async fn deleting_a_mix_deletes_its_contents(pool: SqlitePool) -> ApiResult {
        let db = Db::with_pool(pool.clone()).await?;
        let me = Visitor::new();
        let mix = db.start_mix(&me, "Mix".into(), &rain()).await?;
        assert_eq!(db.mixes(&me).await?, std::slice::from_ref(&mix));
        db.delete_mix(&me, mix.id).await?;

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM videos").fetch_one(&pool).await?;
        assert_eq!(left, 0);
        Ok(())
    }

    #[sqlx::test(migrations = false)]
    async fn strangers_cannot_touch_anything(pool: SqlitePool) -> ApiResult {
        let db = Db::with_pool(pool).await?;
        let (me, stranger) = (Visitor::new(), Visitor::new());
        let mix = db.create_mix(&me, "Mix".into()).await?;
        let player = db.add_player(&me, mix.id, &rain()).await?;
        let video = player.videos[0].id;
        let before = db.mixes(&me).await?;

        assert!(db.mixes(&stranger).await?.is_empty());
        let attempts = [
            db.rename_mix(&stranger, mix.id, "x").await,
            db.delete_mix(&stranger, mix.id).await,
            db.add_player(&stranger, mix.id, &rain()).await.map(drop),
            db.rename_player(&stranger, player.id, "x").await,
            db.set_shuffle(&stranger, player.id, true).await,
            db.delete_player(&stranger, player.id).await,
            db.add_video(&stranger, player.id, &rain()).await.map(drop),
            db.delete_video(&stranger, video).await,
            db.set_volume(&stranger, video, 1).await,
            db.set_trim(&stranger, video, Trim::default()).await,
            db.set_duration(&stranger, video, 1).await,
        ];
        for (index, attempt) in attempts.into_iter().enumerate() {
            assert!(matches!(attempt, Err(ApiError::NotFound)), "attempt {index}: {attempt:?}");
        }
        assert_eq!(db.mixes(&me).await?, before);
        Ok(())
    }
}
