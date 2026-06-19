import net from "node:net";
import { config } from "./config";

const tunnelArgs = config.tunnels.flatMap((t) => [
  "-L",
  `${t.local}:${t.remote.host}:${t.remote.port}`,
]);

// Bash that starts the sidecar container on the VPS, waits for sshd, then
// execs the long-lived SSH tunnel. Prints "tunnels up:" right before exec —
// that's the ready signal both dev.tsx and shell.ts watch for.
export function buildSidecarBashCmd(): string {
  const { vps, vpsUser, sidecar } = config;
  return `
    set -e
    cleanup() { ssh ${vpsUser}@${vps} "podman rm -f ${sidecar.name}" >/dev/null 2>&1 || true; }
    trap cleanup EXIT INT TERM

    echo "starting ${sidecar.name} on ${vps}..."
    ssh ${vpsUser}@${vps} "podman run -d --rm --replace \
      --pull=newer \
      --name ${sidecar.name} \
      --network ${sidecar.network} \
      -p 127.0.0.1:${sidecar.hostPort}:22 \
      -v ${sidecar.authKeys}:/run/host-auth/authorized_keys:ro,Z \
      -e IDLE_TIMEOUT=${sidecar.idleTimeoutSecs} \
      ${sidecar.image} >/dev/null"

    echo "waiting for sshd..."
    until ssh -p ${sidecar.hostPort} \
            -o StrictHostKeyChecking=no \
            -o UserKnownHostsFile=/dev/null \
            -o LogLevel=QUIET \
            -o ConnectTimeout=2 \
            -J ${vpsUser}@${vps} \
            dev@127.0.0.1 true 2>/dev/null; do sleep 0.5; done

    echo "tunnels up:"
    ${config.tunnels.map((t) => `echo "  ${t.remote.host} -> localhost:${t.local}"`).join("\n    ")}

    exec ssh -p ${sidecar.hostPort} \
      -o StrictHostKeyChecking=no \
      -o UserKnownHostsFile=/dev/null \
      -o ServerAliveInterval=30 \
      -o ServerAliveCountMax=3 \
      -J ${vpsUser}@${vps} \
      ${tunnelArgs.join(" \\\n      ")} \
      -N dev@127.0.0.1
  `.trim();
}

export const SIDECAR_READY_PATTERN = /tunnels up:/;

// TCP-probe every forwarded local port. Lets shell.ts skip starting its own
// sidecar when `multiplay dev` is already running (the dev container would be
// killed by --replace and the port forward would clash otherwise).
export async function tunnelsReady(timeoutMs = 500): Promise<boolean> {
  const checks = config.tunnels.map(
    ({ local }) =>
      new Promise<boolean>((resolve) => {
        const socket = net.connect({ host: "127.0.0.1", port: local });
        const done = (ok: boolean) => {
          socket.destroy();
          resolve(ok);
        };
        socket.once("connect", () => done(true));
        socket.once("error", () => done(false));
        setTimeout(() => done(false), timeoutMs);
      }),
  );
  const results = await Promise.all(checks);
  return results.every(Boolean);
}
