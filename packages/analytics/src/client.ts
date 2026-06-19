import type { EventName, EventPayload, Service } from "./events";

export type AnalyticsOptions<S extends Service = Service> = {
  endpoint: string;
  stream: string;
  service: S;
  username: string;
  password: string;
  flushIntervalMs?: number; // default 5000
  maxBatch?: number; // flush once the buffer hits this; default 100
  onError?: (err: unknown) => void;
};

export type Analytics<S extends Service = Service> = {
  track<E extends EventName<S>>(event: E, payload: EventPayload<S, E>): void;
  flush(): Promise<void>;
  stop(): Promise<void>;
};

export function createAnalytics<S extends Service>(
  opts: AnalyticsOptions<S>,
): Analytics<S> {
  const flushIntervalMs = opts.flushIntervalMs ?? 5000;
  const maxBatch = opts.maxBatch ?? 100;
  const auth = `Basic ${Buffer.from(`${opts.username}:${opts.password}`).toString("base64")}`;
  let buffer: Record<string, unknown>[] = [];

  async function flush(): Promise<void> {
    if (buffer.length === 0) return;
    const batch = buffer;
    buffer = [];
    try {
      const res = await fetch(`${opts.endpoint}/api/v1/ingest`, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          "x-p-stream": opts.stream,
          authorization: auth,
        },
        body: JSON.stringify(batch),
      });
      if (!res.ok)
        throw new Error(`analytics ingest "${opts.stream}" → ${res.status}`);
    } catch (err) {
      opts.onError?.(err);
    }
  }

  const timer = setInterval(() => void flush(), flushIntervalMs);
  // Don't keep the event loop alive just for the flush timer.
  timer.unref?.();

  return {
    track(event, payload) {
      buffer.push({
        service: opts.service,
        event,
        ts: new Date().toISOString(),
        ...payload,
      });
      if (buffer.length >= maxBatch) void flush();
    },
    flush,
    async stop() {
      clearInterval(timer);
      await flush();
    },
  };
}
