// Read process.env directly (not @multiplay/env) — kysely-codegen loads this
// config via CJS require, which can't resolve env's ESM-only exports. Runs
// under `multiplay shell`, so MULTIPLAY_MYSQL_URL is already populated.
const config = {
  outFile: "./src/schema.ts",
  dialect: "mysql",
  url: process.env.MULTIPLAY_MYSQL_URL,
};

export default config;
