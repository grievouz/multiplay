import type { Router } from "@multiplay/api/router";
import { createORPCClient } from "@orpc/client";
import { RPCLink } from "@orpc/client/fetch";
import type { RouterClient } from "@orpc/server";

// Derive the api base from where the web is served (no build-time env):
//   localhost:8080      -> http://localhost:3030
//   multiplay.<domain>  -> https://api.multiplay.<domain>
// Override with VITE_API_URL if ever needed.
function apiBase(): string {
  const override = import.meta.env.VITE_API_URL;
  if (typeof override === "string" && override) return override;
  const { protocol, hostname } = window.location;
  if (hostname === "localhost" || hostname === "127.0.0.1") {
    return "http://localhost:3030";
  }
  return `${protocol}//api.${hostname}`;
}

const link = new RPCLink({
  url: `${apiBase()}/rpc`,
  // Send the session cookie on every cross-origin request.
  fetch: (request, init) =>
    globalThis.fetch(request, { ...init, credentials: "include" }),
});

export const client: RouterClient<Router> = createORPCClient(link);
