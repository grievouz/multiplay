import { z } from "zod";

// API DTOs (camelCase) — the contract the web client consumes. Kept separate
// from the snake_case DB rows; `core/map.ts` converts between them.

export const Visibility = z.enum(["private", "unlisted", "public"]);
export type Visibility = z.infer<typeof Visibility>;

export const PlayMode = z.enum(["order", "random"]);
export type PlayMode = z.infer<typeof PlayMode>;

export const VideoSchema = z.object({
  id: z.string(),
  cardId: z.string(),
  youtubeId: z.string(),
  url: z.string(),
  title: z.string(),
  startTime: z.number().int().nonnegative(),
  volume: z.number().int().min(0).max(100),
  position: z.number().int(),
});
export type Video = z.infer<typeof VideoSchema>;

export const CardSchema = z.object({
  id: z.string(),
  playlistId: z.string(),
  name: z.string(),
  playMode: PlayMode,
  position: z.number().int(),
  videos: z.array(VideoSchema),
});
export type Card = z.infer<typeof CardSchema>;

export const PlaylistSchema = z.object({
  id: z.string(),
  name: z.string(),
  visibility: Visibility,
  shareSlug: z.string().nullable(),
  position: z.number().int(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type Playlist = z.infer<typeof PlaylistSchema>;

export const PlaylistTreeSchema = PlaylistSchema.extend({
  cards: z.array(CardSchema),
});
export type PlaylistTree = z.infer<typeof PlaylistTreeSchema>;

export const ResolvedVideoSchema = z.object({
  youtubeId: z.string(),
  url: z.string(),
  title: z.string(),
  thumbnail: z.string().nullable(),
  author: z.string().nullable(),
  startTime: z.number().int().nonnegative(),
});
export type ResolvedVideo = z.infer<typeof ResolvedVideoSchema>;
