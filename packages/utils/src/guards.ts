export type Nullish = null | undefined;

export function assert(
  condition: boolean,
  msg = "Assertion failed",
): asserts condition {
  if (!condition) throw new Error(msg);
}

export function assertNN<T>(
  value: T | Nullish,
  msg = "Value is null or undefined",
): asserts value is T {
  if (value === null || value === undefined) throw new Error(msg);
}

// Type-safe non-null coercion; throws on null/undefined.
export function notNull<T>(
  value: T | Nullish,
  msg = "Value is null or undefined",
): T {
  if (value === null || value === undefined) throw new Error(msg);
  return value;
}

export function isNotNullish<T>(value: T | Nullish): value is T {
  return value !== null && value !== undefined;
}
