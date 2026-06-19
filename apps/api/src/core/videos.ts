import { ORPCError } from "@orpc/server";
import { ulid } from "ulid";
import type { Services } from "../services";
import type { Video } from "../types";
import { toVideo } from "./map";
import { cardOwned, videoOwned } from "./own";
import * as YouTube from "./youtube";

async function loadVideo(s: Services, id: string): Promise<Video> {
  const row = await s.db
    .selectFrom("videos")
    .selectAll()
    .where("id", "=", id)
    .executeTakeFirstOrThrow();
  return toVideo(row);
}

export const Videos = {
  async add(
    s: Services,
    sessionId: string,
    cardId: string,
    url: string,
    startTimeOverride: number | undefined,
  ): Promise<Video> {
    if (!(await cardOwned(s, sessionId, cardId)))
      throw new ORPCError("NOT_FOUND");
    const resolved = await YouTube.resolve(url);
    if (!resolved) {
      throw new ORPCError("BAD_REQUEST", {
        message: "Not a valid YouTube URL",
      });
    }
    const id = ulid();
    const max = await s.db
      .selectFrom("videos")
      .select((eb) => eb.fn.max("position").as("max"))
      .where("card_id", "=", cardId)
      .executeTakeFirst();
    const position = (max?.max ?? -1) + 1;
    await s.db
      .insertInto("videos")
      .values({
        id,
        card_id: cardId,
        youtube_id: resolved.youtubeId,
        url: resolved.url,
        title: resolved.title,
        start_time: startTimeOverride ?? resolved.startTime,
        position,
      })
      .execute();
    return loadVideo(s, id);
  },

  async remove(s: Services, sessionId: string, id: string): Promise<void> {
    if (!(await videoOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db.deleteFrom("videos").where("id", "=", id).execute();
  },

  async setVolume(
    s: Services,
    sessionId: string,
    id: string,
    volume: number,
  ): Promise<Video> {
    if (!(await videoOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db
      .updateTable("videos")
      .set({ volume })
      .where("id", "=", id)
      .execute();
    return loadVideo(s, id);
  },

  async setStartTime(
    s: Services,
    sessionId: string,
    id: string,
    startTime: number,
  ): Promise<Video> {
    if (!(await videoOwned(s, sessionId, id))) throw new ORPCError("NOT_FOUND");
    await s.db
      .updateTable("videos")
      .set({ start_time: startTime })
      .where("id", "=", id)
      .execute();
    return loadVideo(s, id);
  },
};
