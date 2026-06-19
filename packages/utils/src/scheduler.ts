// Minimal interval-based job scheduler. Each job:
//   - fires on a fixed ms interval (no cron syntax — keep it simple)
//   - optionally runs once on start
//   - is protected against overlap (a still-running tick swallows the next fire)
//   - receives a context built per-tick by the `context` factory — the
//     scheduler's "middleware". Like oRPC's context at `.handle` or Hono's
//     middleware, the engine doesn't know what a context is; the caller supplies
//     a factory that turns the per-tick `TickScope` ({ signal, jobName }) into
//     whatever `Ctx` the jobs want, and each job's `fn` receives a ready-made ctx.
//
// stop() aborts in-flight ticks via AbortSignal then awaits them.

export type TickScope = {
  signal: AbortSignal;
  jobName: string;
};

export type Job<Ctx> = {
  name: string;
  intervalMs: number;
  runOnStart?: boolean;
  fn: (ctx: Ctx) => Promise<void> | void;
};

export type SchedulerOptions<Ctx> = {
  // Built once per tick; its return value is passed to the job's `fn`.
  context: (scope: TickScope) => Ctx;
  onError?: (err: unknown, jobName: string) => void;
};

type InFlight = { promise: Promise<void>; abort: AbortController };

export class Scheduler<Ctx> {
  private readonly opts: SchedulerOptions<Ctx>;
  private readonly jobs: Job<Ctx>[] = [];
  private readonly timers = new Map<string, ReturnType<typeof setInterval>>();
  private readonly inflight = new Map<string, InFlight>();
  private stopping = false;

  constructor(opts: SchedulerOptions<Ctx>) {
    this.opts = opts;
  }

  register(...jobs: Job<Ctx>[]): this {
    this.jobs.push(...jobs);
    return this;
  }

  start(): void {
    for (const job of this.jobs) {
      if (job.runOnStart) void this.tick(job);
      this.timers.set(
        job.name,
        setInterval(() => void this.tick(job), job.intervalMs),
      );
    }
  }

  async stop(): Promise<void> {
    this.stopping = true;
    for (const t of this.timers.values()) clearInterval(t);
    this.timers.clear();
    for (const entry of this.inflight.values()) entry.abort.abort();
    await Promise.allSettled([...this.inflight.values()].map((e) => e.promise));
  }

  // Fire a registered job out-of-band. If already running, returns the
  // in-flight promise (same overlap protection as the scheduled tick).
  trigger(name: string): Promise<void> {
    const job = this.jobs.find((j) => j.name === name);
    if (!job) throw new Error(`unknown job: ${name}`);
    return this.tick(job);
  }

  private tick(job: Job<Ctx>): Promise<void> {
    if (this.stopping) return Promise.resolve();
    const existing = this.inflight.get(job.name);
    if (existing) return existing.promise;
    const abort = new AbortController();
    const ctx = this.opts.context({ signal: abort.signal, jobName: job.name });
    const promise = (async () => {
      try {
        await job.fn(ctx);
      } catch (err) {
        this.opts.onError?.(err, job.name);
      }
    })().finally(() => {
      this.inflight.delete(job.name);
    });
    this.inflight.set(job.name, { promise, abort });
    return promise;
  }
}
