import { ORPCError, os } from "@orpc/server";
import { z } from "zod";
import type { Context } from "./context";
import { Cards } from "./core/cards";
import { Playlists } from "./core/playlists";
import { Videos } from "./core/videos";
import * as YouTube from "./core/youtube";
import {
  CardSchema,
  PlaylistSchema,
  PlaylistTreeSchema,
  PlayMode,
  ResolvedVideoSchema,
  VideoSchema,
} from "./types";

const base = os.$context<Context>();
const id = z.string().min(1);
const ok = z.object({ ok: z.literal(true) });

export const router = base.router({
  session: {
    me: base
      .output(z.object({ sessionId: z.string() }))
      .handler(({ context }) => ({ sessionId: context.session.id })),
  },

  youtube: {
    resolve: base
      .input(z.object({ url: z.string().min(1) }))
      .output(ResolvedVideoSchema)
      .handler(async ({ input }) => {
        const resolved = await YouTube.resolve(input.url);
        if (!resolved) {
          throw new ORPCError("BAD_REQUEST", {
            message: "Not a valid YouTube URL",
          });
        }
        return resolved;
      }),
  },

  playlists: {
    list: base
      .output(z.array(PlaylistSchema))
      .handler(({ context }) =>
        Playlists.list(context.services, context.session.id),
      ),
    get: base
      .input(z.object({ id }))
      .output(PlaylistTreeSchema)
      .handler(({ context, input }) =>
        Playlists.getTree(context.services, context.session.id, input.id),
      ),
    create: base
      .input(z.object({ name: z.string().max(255).optional() }))
      .output(PlaylistSchema)
      .handler(({ context, input }) =>
        Playlists.create(
          context.services,
          context.session.id,
          input.name ?? "",
        ),
      ),
    rename: base
      .input(z.object({ id, name: z.string().max(255) }))
      .output(PlaylistSchema)
      .handler(({ context, input }) =>
        Playlists.rename(
          context.services,
          context.session.id,
          input.id,
          input.name,
        ),
      ),
    remove: base
      .input(z.object({ id }))
      .output(ok)
      .handler(async ({ context, input }) => {
        await Playlists.remove(context.services, context.session.id, input.id);
        return { ok: true } as const;
      }),
  },

  cards: {
    create: base
      .input(z.object({ playlistId: id, name: z.string().max(255).optional() }))
      .output(CardSchema)
      .handler(({ context, input }) =>
        Cards.create(
          context.services,
          context.session.id,
          input.playlistId,
          input.name ?? "",
        ),
      ),
    rename: base
      .input(z.object({ id, name: z.string().max(255) }))
      .output(CardSchema)
      .handler(({ context, input }) =>
        Cards.rename(
          context.services,
          context.session.id,
          input.id,
          input.name,
        ),
      ),
    setPlayMode: base
      .input(z.object({ id, playMode: PlayMode }))
      .output(CardSchema)
      .handler(({ context, input }) =>
        Cards.setPlayMode(
          context.services,
          context.session.id,
          input.id,
          input.playMode,
        ),
      ),
    remove: base
      .input(z.object({ id }))
      .output(ok)
      .handler(async ({ context, input }) => {
        await Cards.remove(context.services, context.session.id, input.id);
        return { ok: true } as const;
      }),
  },

  videos: {
    add: base
      .input(
        z.object({
          cardId: id,
          url: z.string().min(1),
          startTime: z.number().int().nonnegative().optional(),
        }),
      )
      .output(VideoSchema)
      .handler(({ context, input }) =>
        Videos.add(
          context.services,
          context.session.id,
          input.cardId,
          input.url,
          input.startTime,
        ),
      ),
    remove: base
      .input(z.object({ id }))
      .output(ok)
      .handler(async ({ context, input }) => {
        await Videos.remove(context.services, context.session.id, input.id);
        return { ok: true } as const;
      }),
    setVolume: base
      .input(z.object({ id, volume: z.number().int().min(0).max(100) }))
      .output(VideoSchema)
      .handler(({ context, input }) =>
        Videos.setVolume(
          context.services,
          context.session.id,
          input.id,
          input.volume,
        ),
      ),
    setStartTime: base
      .input(z.object({ id, startTime: z.number().int().nonnegative() }))
      .output(VideoSchema)
      .handler(({ context, input }) =>
        Videos.setStartTime(
          context.services,
          context.session.id,
          input.id,
          input.startTime,
        ),
      ),
  },
});

export type Router = typeof router;
