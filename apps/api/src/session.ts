import { dbNow } from "@multiplay/db";
import { ulid } from "ulid";
import type { Services } from "./services";

// Anonymous browser session: no auth. The cookie value IS the session id (a
// ULID). First request mints one; everything a visitor owns hangs off it.
export const SESSION_COOKIE = "mp_session";
const ONE_YEAR_SECONDS = 60 * 60 * 24 * 365;

export type Session = { id: string };
export type ResolvedSession = { session: Session; isNew: boolean };

export async function resolveSession(
  services: Services,
  cookieValue: string | undefined,
): Promise<ResolvedSession> {
  if (cookieValue) {
    const row = await services.db
      .selectFrom("sessions")
      .select("id")
      .where("id", "=", cookieValue)
      .executeTakeFirst();
    if (row) {
      // Bump last_seen_at without blocking the response.
      void services.db
        .updateTable("sessions")
        .set({ last_seen_at: dbNow() })
        .where("id", "=", row.id)
        .execute()
        .catch(() => {});
      return { session: { id: row.id }, isNew: false };
    }
  }
  const id = ulid();
  await services.db.insertInto("sessions").values({ id }).execute();
  return { session: { id }, isNew: true };
}

export function sessionCookie(id: string): string {
  // Secure only in prod — dev runs over http://localhost.
  const secure = process.env.NODE_ENV === "production" ? "; Secure" : "";
  return `${SESSION_COOKIE}=${id}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${ONE_YEAR_SECONDS}${secure}`;
}
