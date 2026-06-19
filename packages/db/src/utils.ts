import { sql, type Expression } from "kysely";

export function values<T>(expr: Expression<T>) {
  return sql<T>`VALUES(${expr})`;
}

// Match MySQL's DATETIME precision (no ms) so round-trip comparisons hold.
export function dbNow(): Date {
  const now = new Date();
  now.setMilliseconds(0);
  return now;
}
