import { defineConfig, loadEnv } from "vite";
import react from "@vitejs/plugin-react";
import tsconfigPaths from "vite-tsconfig-paths";

// Loads .env / .env.local from the closest ancestor — vite has its own
// env-loading mechanism, no need to import @multiplay/env at build time
// (which would require process.env populated before vite even starts).
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd() + "/../..", "MULTIPLAY_");
  const port = Number(env.MULTIPLAY_WEB_PORT) || 8080;
  return {
    plugins: [react(), tsconfigPaths()],
    server: { port, strictPort: true },
  };
});
