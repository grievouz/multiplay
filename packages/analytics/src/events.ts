// Central registry of every analytics event, grouped by service. This map is
// the single source of truth: `track()` is typed against it. Each top-level
// key is a service; each nested key is an event name within that service.
// `service` and `event` ride along as columns on every row — the Parseable
// stream is the environment (prod/dev), not the service.
//
// Compile-time types only — no runtime validation. Events come from our own
// typed code, so the TS types are the guardrail. Add events freely; just keep
// a field's TYPE stable over time — Parseable's columnar store rejects
// changing a column's type once inferred (e.g. `status` stays a number).
export type EventMap = {
  worker: {
    // One row per fetch. Nearly every dashboard panel (throughput, ok-rate,
    // status breakdown, latency, challenge rate, per-slot) is an aggregation
    // of this single event.
    scrape: {
      scrape_target_id: string;
      scrape_target_url: string;
      http_status: number | null;
      is_ok: boolean;
      // Real fetch latency in ms — MUST be measured inside the rate-limiter
      // callback (after the slot is granted), not around the queue wait.
      fetch_duration_ms: number;
      warmer_slot: string | null;
      was_challenged: boolean;
      // Body dedup signal: true = an identical blob already existed (PUT
      // skipped), false = body newly written, null = no body stored
      // (error/non-2xx). Refetch-dedup rate over a window ≈ avg(body_is_duplicate)
      // where non-null.
      body_is_duplicate: boolean | null;
    };
    // Periodic health gauge for the scrape frontier — the single break-detector
    // for a single-worker system. Emitted every N batches, not per fetch.
    backlog: {
      overdue_count: number;
      oldest_due_age_sec: number;
      systemic_rate: number;
    };
  };
  warmer: {
    cookie_refresh: {
      warmer_slot: string;
      refresh_duration_ms: number;
      is_ok: boolean;
    };
  };
};

export type Service = keyof EventMap;
export type EventName<S extends Service> = keyof EventMap[S] & string;
export type EventPayload<
  S extends Service,
  E extends EventName<S>,
> = EventMap[S][E];

// ── Compile-time field-collision guard ───────────────────────────────────────
// All events ship into ONE per-env stream, so a field NAME is global: Parseable
// locks its column type on first ingest, and a later event reusing that name
// with a different type is silently dropped at ingest. TypeScript won't catch
// that on its own (the fields live on different payloads), so this turns it into
// a build error. Only the non-null base type must agree across events —
// nullability differences are fine (Parseable columns are nullable anyway).
type AllPayloads<M> = {
  [S in keyof M]: { [E in keyof M[S]]: M[S][E] }[keyof M[S]];
}[keyof M];

// Merged non-null type a field carries across every event that declares it.
type FieldBase<M, K extends PropertyKey> =
  AllPayloads<M> extends infer P
    ? P extends Record<K, infer V>
      ? NonNullable<V>
      : never
    : never;

// A key clashes when the merged base across all events is wider than this
// event's base — i.e. some other event declared the same name with a different
// type (nullability ignored, since Parseable columns are nullable anyway).
type ClashingKeys<M, Pay> = {
  [K in keyof Pay]: [FieldBase<M, K & PropertyKey>] extends [
    NonNullable<Pay[K]>,
  ]
    ? never
    : K;
}[keyof Pay];

type FieldCollisions<M> = {
  [S in keyof M]: { [E in keyof M[S]]: ClashingKeys<M, M[S][E]> }[keyof M[S]];
}[keyof M];

type NoCollisions<M> = [FieldCollisions<M>] extends [never]
  ? true
  : {
      ERROR: "Event field reused with a conflicting type across events";
      offending: FieldCollisions<M>;
    };

type AssertTrue<T extends true> = T;

// Errors here (with the offending field names) if two events declare the same
// field name with conflicting non-null types.
export type _EventFieldsAreCollisionFree = AssertTrue<NoCollisions<EventMap>>;
