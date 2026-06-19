import { serve } from "@hono/node-server";
import { onError } from "@orpc/server";
import { RPCHandler } from "@orpc/server/fetch";
import { Hono } from "hono";
import { getCookie } from "hono/cookie";
import { createContext } from "./context";
import { env } from "./env";
import { router } from "./router";
import { createServices } from "./services";
import { resolveSession, SESSION_COOKIE, sessionCookie } from "./session";

const services = createServices();

const handler = new RPCHandler(router, {
  interceptors: [onError((err) => services.logger.error({ err }, "rpc error"))],
});

const allowedOrigins = new Set(
  env.MULTIPLAY_WEB_ORIGIN.split(",")
    .map((o) => o.trim())
    .filter(Boolean),
);

const hono = new Hono();

// CORS for the configured web origin(s), with credentials (the session cookie).
hono.use("*", async (c, next) => {
  const origin = c.req.header("origin");
  if (origin && allowedOrigins.has(origin)) {
    c.header("access-control-allow-origin", origin);
    c.header("access-control-allow-credentials", "true");
    c.header("access-control-allow-headers", "content-type");
    c.header("access-control-allow-methods", "GET,POST,OPTIONS");
    c.header("vary", "origin");
  }
  if (c.req.method === "OPTIONS") return c.body(null, 204);
  return next();
});

// Request log: method, path, status, latency.
hono.use("*", async (c, next) => {
  const t0 = Date.now();
  await next();
  services.logger.info(
    {
      method: c.req.method,
      path: new URL(c.req.url).pathname,
      status: c.res.status,
      ms: Date.now() - t0,
    },
    "request",
  );
});

hono.get("/health", (c) => c.text("ok"));

hono.use("/rpc/*", async (c) => {
  const { session, isNew } = await resolveSession(
    services,
    getCookie(c, SESSION_COOKIE),
  );
  const { matched, response } = await handler.handle(c.req.raw, {
    prefix: "/rpc",
    context: createContext(services, session, c.req.raw.signal),
  });
  if (!matched) return c.notFound();
  const out = new Response(response.body, response);
  // The oRPC response is a fresh Response, so re-apply CORS here — headers set
  // via c.header() in the middleware don't carry onto a raw `new Response`.
  const origin = c.req.header("origin");
  if (origin && allowedOrigins.has(origin)) {
    out.headers.set("access-control-allow-origin", origin);
    out.headers.set("access-control-allow-credentials", "true");
    out.headers.append("vary", "origin");
  }
  if (isNew) out.headers.append("set-cookie", sessionCookie(session.id));
  return out;
});

const server = serve(
  { fetch: hono.fetch, port: env.MULTIPLAY_API_PORT, hostname: "0.0.0.0" },
  (info) => services.logger.info({ port: info.port }, "api listening"),
);

for (const sig of ["SIGTERM", "SIGINT"] as const) {
  process.on(sig, async () => {
    services.logger.info({ sig }, "shutting down");
    server.close();
    await services.dispose();
    process.exit(0);
  });
}
