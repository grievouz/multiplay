import { Kysely, MysqlDialect } from "kysely";
import { createPool } from "mysql2";
export * as Schema from "./schema";
import type { DB as DatabaseSchema } from "./schema";

export type DB = Kysely<DatabaseSchema>;
export type DBSchema = DatabaseSchema;

export type CreateDialectOptions = { url: string };

export function createDialect(options: CreateDialectOptions) {
  return new MysqlDialect({ pool: createPool(options.url) });
}
export type CreateDBOptions = { url: string };

export function createDB(options: CreateDBOptions): DB {
  return new Kysely<DatabaseSchema>({ dialect: createDialect(options) });
}

export * from "./utils";
