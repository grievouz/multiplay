import { z } from "zod";
import type { ResolvedVideo } from "../types";

const VIDEO_ID_PATTERNS = [
  /(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/embed\/)([\w-]+)/,
  /youtube\.com\/watch\?.*v=([\w-]+)/,
];

export function extractVideoId(url: string): string | null {
  for (const pattern of VIDEO_ID_PATTERNS) {
    const match = pattern.exec(url);
    if (match) return match[1];
  }
  return null;
}

export function extractStartTime(url: string): number {
  const match = /[?&](?:t|start)=(\d+)/.exec(url);
  return match ? Number.parseInt(match[1], 10) : 0;
}

const OEmbedSchema = z.object({
  title: z.string().optional(),
  thumbnail_url: z.string().optional(),
  author_name: z.string().optional(),
});

// Resolve a YouTube URL into a structured video (id, title, thumbnail) via the
// public oEmbed endpoint — done server-side to avoid client CORS/rate limits.
// Returns null only when the URL isn't a recognisable YouTube video.
export async function resolve(url: string): Promise<ResolvedVideo | null> {
  const youtubeId = extractVideoId(url);
  if (!youtubeId) return null;
  const startTime = extractStartTime(url);

  let title = "";
  let thumbnail: string | null = null;
  let author: string | null = null;
  try {
    const endpoint = `https://www.youtube.com/oembed?url=${encodeURIComponent(url)}&format=json`;
    const res = await fetch(endpoint);
    if (res.ok) {
      const parsed = OEmbedSchema.safeParse(await res.json());
      if (parsed.success) {
        title = parsed.data.title ?? "";
        thumbnail = parsed.data.thumbnail_url ?? null;
        author = parsed.data.author_name ?? null;
      }
    }
  } catch {
    // Best-effort: oEmbed can fail (private/removed video). Fall through to a
    // stub title so the video can still be added.
  }
  if (!title) title = `Video ${youtubeId}`;

  return { youtubeId, url, title, thumbnail, author, startTime };
}
