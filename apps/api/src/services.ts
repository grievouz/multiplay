import { createDB, type DB } from "@multiplay/db";
import { container, eager } from "@multiplay/utils";
import { pino } from "pino";
import { env } from "./env";

export function createServices() {
  const services = container({
    logger: eager(() => pino({ level: process.env.LOG_LEVEL ?? "info" })),
    db: eager<DB>(
      () => createDB({ url: env.MULTIPLAY_MYSQL_URL }),
      async (db) => {
        await db.destroy();
      },
    ),
  });
  return services;
}

export type Services = ReturnType<typeof createServices>;
