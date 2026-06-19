// Walks up from cwd to find the repo's .env and (if present) .env.local,
// then merges into process.env with precedence: process.env > .env.local > .env.
// Supports ${VAR} expansion against the merged map (so order within a file
// doesn't matter, and .env can reference secrets from .env.local).
// Side-effect import.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

function findEnvDir(start = process.cwd()): string | null {
  let dir = resolve(start);
  while (true) {
    if (existsSync(join(dir, ".env"))) return dir;
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

function parseDotenv(content: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const raw of content.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const eq = line.indexOf("=");
    if (eq === -1) continue;
    const key = line.slice(0, eq).trim();
    let value = line.slice(eq + 1).trim();
    if (
      (value.startsWith('"') && value.endsWith('"')) ||
      (value.startsWith("'") && value.endsWith("'"))
    ) {
      value = value.slice(1, -1);
    }
    out[key] = value;
  }
  return out;
}

const REF_RE = /\$\{([A-Z_][A-Z0-9_]*)\}/g;

function expand(value: string, raw: Map<string, string>, depth = 0): string {
  if (depth > 10) return value;
  return value.replace(REF_RE, (_, name: string) => {
    if (process.env[name] !== undefined) return process.env[name];
    if (raw.has(name)) return expand(raw.get(name)!, raw, depth + 1);
    return "";
  });
}

const dir = findEnvDir();
if (dir) {
  // .env.local wins over .env on collision.
  const raw = new Map<string, string>();
  for (const file of [".env.local", ".env"]) {
    const path = join(dir, file);
    if (!existsSync(path)) continue;
    for (const [k, v] of Object.entries(
      parseDotenv(readFileSync(path, "utf8")),
    )) {
      if (!raw.has(k)) raw.set(k, v);
    }
  }
  // process.env (real shell env) wins over both files.
  for (const [k, v] of raw) {
    if (process.env[k] === undefined) process.env[k] = expand(v, raw);
  }
}
