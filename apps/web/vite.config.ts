import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, loadEnv } from "vite";
import tsconfigPaths from "vite-tsconfig-paths";

// loadEnv reads MULTIPLAY_* from the repo root only to pick the dev server port.
// It is NOT exposed to the client bundle (no envPrefix) — the app derives the
// api URL from window.location at runtime, so no secret can leak in.
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, `${process.cwd()}/../..`, "MULTIPLAY_");
  const port = Number(env.MULTIPLAY_WEB_PORT) || 8080;
  return {
    plugins: [react(), tailwindcss(), tsconfigPaths()],
    server: { port, strictPort: true },
  };
});
