import type { Services } from "../services";

// Ownership checks: a session owns a playlist directly, and owns a card/video
// transitively through the playlist. Every mutation gates on one of these.

export async function playlistOwned(
  s: Services,
  sessionId: string,
  playlistId: string,
): Promise<boolean> {
  const row = await s.db
    .selectFrom("playlists")
    .select("id")
    .where("id", "=", playlistId)
    .where("session_id", "=", sessionId)
    .executeTakeFirst();
  return row !== undefined;
}

export async function cardOwned(
  s: Services,
  sessionId: string,
  cardId: string,
): Promise<boolean> {
  const row = await s.db
    .selectFrom("cards")
    .innerJoin("playlists", "playlists.id", "cards.playlist_id")
    .where("cards.id", "=", cardId)
    .where("playlists.session_id", "=", sessionId)
    .select("cards.id")
    .executeTakeFirst();
  return row !== undefined;
}

export async function videoOwned(
  s: Services,
  sessionId: string,
  videoId: string,
): Promise<boolean> {
  const row = await s.db
    .selectFrom("videos")
    .innerJoin("cards", "cards.id", "videos.card_id")
    .innerJoin("playlists", "playlists.id", "cards.playlist_id")
    .where("videos.id", "=", videoId)
    .where("playlists.session_id", "=", sessionId)
    .select("videos.id")
    .executeTakeFirst();
  return row !== undefined;
}
