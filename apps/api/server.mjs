// Mock api. Replace with real Hono/Pothos/Relay server later.
import http from "node:http";

const PORT = parseInt(process.env.PORT ?? "3030", 10);
const SHUTDOWN_TIMEOUT_MS = 10_000;

const server = http.createServer((req, res) => {
  if (req.url === "/health") {
    res.writeHead(200, { "content-type": "text/plain" });
    res.end("ok");
    return;
  }
  res.writeHead(200, { "content-type": "application/json" });
  res.end(
    JSON.stringify(
      {
        service: "api",
        url: req.url,
        method: req.method,
        headers: req.headers,
        hostname: process.env.HOSTNAME,
        now: new Date().toISOString(),
      },
      null,
      2,
    ),
  );
});

server.listen(PORT, "0.0.0.0", () => {
  console.log(`[api] listening on :${PORT}`);
});

let shuttingDown = false;
function shutdown(signal) {
  if (shuttingDown) return;
  shuttingDown = true;
  console.log(`[api] ${signal} received, draining...`);

  // server.close() waits for IN-FLIGHT requests, but by default it does NOT
  // close idle keep-alive sockets — so a browser tab keeping a connection
  // open will hang shutdown forever. closeIdleConnections() bumps idle ones
  // immediately; closeAllConnections() force-closes any remaining after a
  // short grace period.
  server.closeIdleConnections?.();

  server.close((err) => {
    if (err) {
      console.error(`[api] close error: ${err.message}`);
      process.exit(1);
    }
    console.log("[api] http server closed");
    process.exit(0);
  });

  // After 2s, force-close still-active connections so the listener can free
  // the port even if a client is being uncooperative.
  setTimeout(() => server.closeAllConnections?.(), 2000).unref();

  // Hard force-exit ceiling.
  setTimeout(() => {
    console.error(`[api] force-exit after ${SHUTDOWN_TIMEOUT_MS}ms`);
    process.exit(1);
  }, SHUTDOWN_TIMEOUT_MS).unref();
}

process.on("SIGTERM", () => shutdown("SIGTERM"));
process.on("SIGINT", () => shutdown("SIGINT"));
