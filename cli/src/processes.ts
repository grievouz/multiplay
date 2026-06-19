import { spawn, type ChildProcess } from "node:child_process";

export type ProcSpec = {
  id: string;
  label: string;
  cmd: string;
  args: string[];
  cwd?: string;
  env?: NodeJS.ProcessEnv;
  shell?: boolean;
  /** Don't start until this other spec's `ready` is true (or it has no
   *  readyPattern and has been spawned). */
  dependsOn?: string;
  /** Once any log line matches this, the proc is considered "ready" and any
   *  dependents queued behind it can spawn. */
  readyPattern?: RegExp;
};

export type ProcStatus =
  | "waiting"
  | "starting"
  | "running"
  | "exited"
  | "errored";

export type ProcState = {
  status: ProcStatus;
  exitCode: number | null;
  pid: number | null;
  logs: string[];
  ready: boolean;
};

const MAX_LOG_LINES = 2000;

export class ProcManager {
  readonly specs: ProcSpec[];
  readonly children = new Map<string, ChildProcess>();
  readonly state = new Map<string, ProcState>();
  private listeners = new Set<(id: string) => void>();

  constructor(specs: ProcSpec[]) {
    this.specs = specs;
    for (const s of specs) {
      this.state.set(s.id, {
        status: s.dependsOn ? "waiting" : "starting",
        exitCode: null,
        pid: null,
        logs: [],
        ready: false,
      });
    }
  }

  onChange(fn: (id: string) => void) {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  private emit(id: string) {
    for (const l of this.listeners) l(id);
  }

  private isDepReady(spec: ProcSpec): boolean {
    if (!spec.dependsOn) return true;
    return this.state.get(spec.dependsOn)?.ready === true;
  }

  /** Start any waiting spec whose dependency has now become ready. */
  private kickDependents() {
    for (const s of this.specs) {
      const st = this.state.get(s.id)!;
      if (st.status === "waiting" && this.isDepReady(s)) {
        st.status = "starting";
        this.start(s.id);
      }
    }
  }

  private markReady(id: string) {
    const st = this.state.get(id)!;
    if (st.ready) return;
    st.ready = true;
    this.emit(id);
    this.kickDependents();
  }

  start(id: string) {
    const spec = this.specs.find((s) => s.id === id);
    if (!spec) return;
    if (this.children.has(id)) return;
    if (!this.isDepReady(spec)) return; // still gated

    const child = spec.shell
      ? spawn(spec.cmd, { cwd: spec.cwd, env: spec.env, shell: true })
      : spawn(spec.cmd, spec.args, { cwd: spec.cwd, env: spec.env });

    this.children.set(id, child);
    const st = this.state.get(id)!;
    st.status = "running";
    st.pid = child.pid ?? null;
    st.exitCode = null;
    // No readyPattern → trivially ready right after spawn (so its own
    // dependents can start in turn).
    if (!spec.readyPattern) st.ready = true;
    this.emit(id);
    if (!spec.readyPattern) this.kickDependents();

    const push = (line: string) => {
      st.logs.push(line);
      if (st.logs.length > MAX_LOG_LINES)
        st.logs.splice(0, st.logs.length - MAX_LOG_LINES);
      if (spec.readyPattern && !st.ready && spec.readyPattern.test(line)) {
        this.markReady(id);
      } else {
        this.emit(id);
      }
    };

    const handle = (chunk: Buffer) =>
      chunk
        .toString()
        .split(/\r?\n/)
        .forEach((l) => {
          if (l.length) push(l);
        });

    child.stdout?.on("data", handle);
    child.stderr?.on("data", handle);

    child.on("exit", (code, signal) => {
      st.status = code === 0 ? "exited" : "errored";
      st.exitCode = code;
      // Reset ready flag so dependents won't try to start after a crash.
      st.ready = false;
      this.children.delete(id);
      push(`[exited code=${code} signal=${signal ?? "-"}]`);
      this.emit(id);
    });
  }

  startAll() {
    for (const s of this.specs) this.start(s.id);
  }

  stop(id: string, signal: NodeJS.Signals = "SIGTERM") {
    this.children.get(id)?.kill(signal);
  }

  restart(id: string) {
    const c = this.children.get(id);
    if (c) {
      c.once("exit", () => this.start(id));
      c.kill("SIGTERM");
    } else {
      this.start(id);
    }
  }

  private async waitForEmpty(timeoutMs: number): Promise<void> {
    if (this.children.size === 0) return;
    await new Promise<void>((resolve) => {
      const t = setInterval(() => {
        if (this.children.size === 0) {
          clearInterval(t);
          resolve();
        }
      }, 50);
      setTimeout(() => {
        clearInterval(t);
        resolve();
      }, timeoutMs);
    });
  }

  /**
   * Best-effort graceful shutdown. SIGTERM first, wait, then SIGKILL anything
   * still alive. Returns only when all children are reaped (or the brutal
   * timeout passes). Critical to call before process.exit so listener ports
   * are actually released and we don't leave zombies holding e.g. :3030.
   */
  async stopAll(signal: NodeJS.Signals = "SIGTERM"): Promise<void> {
    const ids = [...this.children.keys()];
    for (const id of ids) this.stop(id, signal);
    await this.waitForEmpty(3_000);

    // Escalate anything that didn't honor SIGTERM. Snapshot the keys via
    // spread because `stop()` mutates this.children during iteration.
    if (this.children.size > 0) {
      // oxlint-disable-next-line no-useless-spread
      for (const id of [...this.children.keys()]) this.stop(id, "SIGKILL");
      await this.waitForEmpty(500);
    }
  }
}
