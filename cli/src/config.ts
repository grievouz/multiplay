// Shared config across CLI subcommands. Env vars validated + coerced via Zod.
import os from "node:os";
import { z } from "zod";

const laptopUser = os.userInfo().username;

const envSchema = z.object({
  MULTIPLAY_VPS: z.string().default("uwu-chan.cloud"),
  MULTIPLAY_VPS_USER: z.string().default("server"),
  MULTIPLAY_SIDECAR_NAME: z.string().optional(),
  MULTIPLAY_SIDECAR_IMAGE: z
    .string()
    .default("ghcr.io/grievouz/multiplay-dev-sidecar:main"),
  MULTIPLAY_NETWORK: z.string().default("multiplay_internal"),
  MULTIPLAY_HOST_PORT: z.coerce.number().int().min(1).max(65535).default(2222),
  MULTIPLAY_AUTH_KEYS: z.string().optional(),
  MULTIPLAY_IDLE_TIMEOUT: z.coerce.number().int().positive().default(300),
  MULTIPLAY_STACK_DIR: z.string().default("~/stacks/multiplay"),
});

const env = envSchema.parse(process.env);

export const config = {
  vps: env.MULTIPLAY_VPS,
  vpsUser: env.MULTIPLAY_VPS_USER,
  stackDir: env.MULTIPLAY_STACK_DIR,
  laptopUser,

  sidecar: {
    name: env.MULTIPLAY_SIDECAR_NAME ?? `dev-sidecar-${laptopUser}`,
    image: env.MULTIPLAY_SIDECAR_IMAGE,
    network: env.MULTIPLAY_NETWORK,
    hostPort: env.MULTIPLAY_HOST_PORT,
    authKeys:
      env.MULTIPLAY_AUTH_KEYS ??
      `/home/${env.MULTIPLAY_VPS_USER}/.ssh/authorized_keys`,
    idleTimeoutSecs: env.MULTIPLAY_IDLE_TIMEOUT,
  },

  tunnels: [
    { local: 3306, remote: { host: "mysql", port: 3306 } },
    { local: 6379, remote: { host: "redis", port: 6379 } },
    { local: 7700, remote: { host: "meilisearch", port: 7700 } },
    { local: 8000, remote: { host: "analytics", port: 8000 } },
  ],

  remoteServices: [
    { id: "mysql", container: "multiplay_mysql" },
    { id: "redis", container: "multiplay_redis" },
    { id: "meilisearch", container: "multiplay_meilisearch" },
    { id: "analytics", container: "multiplay_analytics" },
  ],
} as const;

export type Config = typeof config;
