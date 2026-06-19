import type { Services } from "./services";
import type { Session } from "./session";

// Per-request oRPC context. The session is resolved by the Hono middleware
// before the handler runs, so every procedure can trust `context.session`.
export type Context = {
  services: Services;
  session: Session;
  signal: AbortSignal;
};

export function createContext(
  services: Services,
  session: Session,
  signal: AbortSignal,
): Context {
  return { services, session, signal };
}
