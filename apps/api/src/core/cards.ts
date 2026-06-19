import { ORPCError } from "@orpc/server";
import { ulid } from "ulid";
import type { Services } from "../services";
import type { Card, PlayMode } from "../types";
import { toCard } from "./map";
import { cardOwned, playlistOwned } from "./own";

async function loadCard(s: Services, id: string): Promise<Card> {
  const card = await s.db
    .selectFrom("cards")
    .selectAll()
    .where("id", "=", id)
    .executeTakeFirstOrThrow();
  const videos = await s.db
    .selectFrom("videos")
    .selectAll()
    .where("card_id", "=", id)
    .orderBy("position")
    .orderBy("created_at")
    .execute();
  return toCard(card, videos);
}

export const Cards = {
  async create(
    s: Services,
    sessionId: string,
    playlistId: string,
    name: string,
  ): Promise<Card> {
    if (!(await playlistOwned(s, sessionId, playlistId))) {
      throw new ORPCError("NOT_FOUND");
    }
    const id = ulid();
    const max = await s.db
      .selectFrom("cards")
      .select((eb) => eb.fn.max("position").as("max"))
      .where("playlist_id", "=", playlistId)
      .executeTakeFirst();
    const position = (max?.max ?? -1) + 1;
    await s.db
      .insertInto("cards")
      .values({ id, playlist_id: playlistId, name, position })
      .execute();
    return loadCard(s, id);
  },

  async rename(
    s: Services,
    sessionId: string,
    id: string,
    name: string,
  ): Promise<Card> {
    if (!(await cardOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db
      .updateTable("cards")
      .set({ name })
      .where("id", "=", id)
      .execute();
    return loadCard(s, id);
  },

  async setPlayMode(
    s: Services,
    sessionId: string,
    id: string,
    playMode: PlayMode,
  ): Promise<Card> {
    if (!(await cardOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db
      .updateTable("cards")
      .set({ play_mode: playMode })
      .where("id", "=", id)
      .execute();
    return loadCard(s, id);
  },

  async remove(s: Services, sessionId: string, id: string): Promise<void> {
    if (!(await cardOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db.deleteFrom("cards").where("id", "=", id).execute();
  },
};
