import type { DBSchema } from "@multiplay/db";
import type { Selectable } from "kysely";
import type { Card, Playlist, PlaylistTree, Video } from "../types";

export type VideoRow = Selectable<DBSchema["videos"]>;
export type CardRow = Selectable<DBSchema["cards"]>;
export type PlaylistRow = Selectable<DBSchema["playlists"]>;

export function toVideo(v: VideoRow): Video {
  return {
    id: v.id,
    cardId: v.card_id,
    youtubeId: v.youtube_id,
    url: v.url,
    title: v.title,
    startTime: v.start_time,
    volume: v.volume,
    position: v.position,
  };
}

export function toCard(card: CardRow, videos: VideoRow[]): Card {
  return {
    id: card.id,
    playlistId: card.playlist_id,
    name: card.name,
    playMode: card.play_mode,
    position: card.position,
    videos: videos.map(toVideo),
  };
}

export function toPlaylist(p: PlaylistRow): Playlist {
  return {
    id: p.id,
    name: p.name,
    visibility: p.visibility,
    shareSlug: p.share_slug,
    position: p.position,
    createdAt: p.created_at.toISOString(),
    updatedAt: p.updated_at.toISOString(),
  };
}

export function toTree(
  p: PlaylistRow,
  cards: CardRow[],
  videosByCard: Map<string, VideoRow[]>,
): PlaylistTree {
  return {
    ...toPlaylist(p),
    cards: cards.map((c) => toCard(c, videosByCard.get(c.id) ?? [])),
  };
}
