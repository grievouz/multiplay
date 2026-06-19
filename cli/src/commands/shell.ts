// `multiplay shell -- <cmd> [args...]` — runs <cmd> with .env vars loaded and
// the sidecar SSH tunnels up. Skips spawning a sidecar if one is already up
// (i.e. `multiplay dev` is running elsewhere — otherwise the port-forwards
// would clash and --replace would kill dev's container).
import { spawn, type ChildProcess } from "node:child_process";
import { Command } from "commander";
import {
  buildSidecarBashCmd,
  SIDECAR_READY_PATTERN,
  tunnelsReady,
} from "~/sidecar";

const SIDECAR_TIMEOUT_MS = 60_000;

async function startSidecar(): Promise<ChildProcess> {
  const child = spawn("bash", ["-c", buildSidecarBashCmd()], {
    stdio: ["ignore", "pipe", "inherit"],
  });

  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(
      () =>
        reject(
          new Error(
            `sidecar did not become ready within ${SIDECAR_TIMEOUT_MS}ms`,
          ),
        ),
      SIDECAR_TIMEOUT_MS,
    );
    let buf = "";
    child.stdout.on("data", (chunk: Buffer) => {
      const s = chunk.toString();
      process.stderr.write(s);
      buf += s;
      if (SIDECAR_READY_PATTERN.test(buf)) {
        clearTimeout(timer);
        resolve();
      }
    });
    child.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`sidecar exited (code ${code}) before tunnels were up`));
    });
  });

  // The bash prints "tunnels up:" BEFORE `exec ssh -L`, so the local ports
  // aren't actually bound yet. Poll until they accept connections.
  const deadline = Date.now() + 10_000;
  // oxlint-disable no-await-in-loop
  while (!(await tunnelsReady())) {
    if (Date.now() > deadline)
      throw new Error("tunnels did not bind within 10s");
    await new Promise((r) => setTimeout(r, 200));
  }
  // oxlint-enable no-await-in-loop

  return child;
}

export function shellCommand(): Command {
  return new Command("shell")
    .description("Run a command with multiplay env + sidecar tunnels")
    .allowUnknownOption(true)
    .argument("<cmd...>", "command to run (use -- before flags meant for it)")
    .action(async (cmdAndArgs: string[]) => {
      if (cmdAndArgs.length === 0) {
        console.error("usage: multiplay shell -- <command> [args...]");
        process.exit(2);
      }

      const sidecar = (await tunnelsReady()) ? null : await startSidecar();

      const [cmd, ...args] = cmdAndArgs;
      const child = spawn(cmd, args, { stdio: "inherit" });
      child.on("exit", (code, signal) => {
        sidecar?.kill("SIGTERM");
        if (signal) process.kill(process.pid, signal);
        else process.exit(code ?? 0);
      });
    });
}
