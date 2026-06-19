import { z } from "zod";

// Parsed + validated eagerly at startup (this module loads before the server
// binds). A missing/invalid var crashes the process immediately.
const envSchema = z.object({
  MULTIPLAY_MYSQL_URL: z.url(),
  MULTIPLAY_API_PORT: z.coerce.number().int().positive(),
  // Comma-separated browser origins allowed to call the api with credentials
  // (the session cookie). e.g. "http://localhost:8080".
  MULTIPLAY_WEB_ORIGIN: z.string().min(1),
});

export const env = envSchema.parse(process.env);
