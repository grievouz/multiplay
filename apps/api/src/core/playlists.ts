import { ORPCError } from "@orpc/server";
import { ulid } from "ulid";
import type { Services } from "../services";
import type { Playlist, PlaylistTree } from "../types";
import { type VideoRow, toPlaylist, toTree } from "./map";

export const Playlists = {
  async list(s: Services, sessionId: string): Promise<Playlist[]> {
    const rows = await s.db
      .selectFrom("playlists")
      .selectAll()
      .where("session_id", "=", sessionId)
      .orderBy("position")
      .orderBy("created_at")
      .execute();
    return rows.map(toPlaylist);
  },

  async getTree(
    s: Services,
    sessionId: string,
    id: string,
  ): Promise<PlaylistTree> {
    const playlist = await s.db
      .selectFrom("playlists")
      .selectAll()
      .where("id", "=", id)
      .where("session_id", "=", sessionId)
      .executeTakeFirst();
    if (!playlist) throw new ORPCError("NOT_FOUND");

    const cards = await s.db
      .selectFrom("cards")
      .selectAll()
      .where("playlist_id", "=", id)
      .orderBy("position")
      .orderBy("created_at")
      .execute();

    const videosByCard = new Map<string, VideoRow[]>();
    if (cards.length > 0) {
      const videos = await s.db
        .selectFrom("videos")
        .selectAll()
        .where(
          "card_id",
          "in",
          cards.map((c) => c.id),
        )
        .orderBy("position")
        .orderBy("created_at")
        .execute();
      for (const v of videos) {
        const list = videosByCard.get(v.card_id) ?? [];
        list.push(v);
        videosByCard.set(v.card_id, list);
      }
    }
    return toTree(playlist, cards, videosByCard);
  },

  async create(
    s: Services,
    sessionId: string,
    name: string,
  ): Promise<Playlist> {
    const id = ulid();
    const max = await s.db
      .selectFrom("playlists")
      .select((eb) => eb.fn.max("position").as("max"))
      .where("session_id", "=", sessionId)
      .executeTakeFirst();
    const position = (max?.max ?? -1) + 1;
    await s.db
      .insertInto("playlists")
      .values({ id, session_id: sessionId, name, position })
      .execute();
    const row = await s.db
      .selectFrom("playlists")
      .selectAll()
      .where("id", "=", id)
      .executeTakeFirstOrThrow();
    return toPlaylist(row);
  },

  async rename(
    s: Services,
    sessionId: string,
    id: string,
    name: string,
  ): Promise<Playlist> {
    if (!(await owns(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db
      .updateTable("playlists")
      .set({ name })
      .where("id", "=", id)
      .execute();
    const row = await s.db
      .selectFrom("playlists")
      .selectAll()
      .where("id", "=", id)
      .executeTakeFirstOrThrow();
    return toPlaylist(row);
  },

  async remove(s: Services, sessionId: string, id: string): Promise<void> {
    if (!(await owns(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    // cards + videos cascade via FK ON DELETE CASCADE.
    await s.db.deleteFrom("playlists").where("id", "=", id).execute();
  },
};

async function owns(
  s: Services,
  sessionId: string,
  id: string,
): Promise<boolean> {
  const row = await s.db
    .selectFrom("playlists")
    .select("id")
    .where("id", "=", id)
    .where("session_id", "=", sessionId)
    .executeTakeFirst();
  return row !== undefined;
}
