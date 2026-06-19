// A resource in a DI container: how to construct it, optionally tear it down,
// and whether to build it eagerly (at container creation) or lazily (on first
// read). Method syntax keeps the params bivariant so a `Resource<DB>` is
// assignable to the `Resource<unknown>` the container constraint expects.
export type Resource<T> = {
  create(): T;
  dispose?(value: T): void | Promise<void>;
  eager: boolean;
};

// Built on first read, memoized.
export function lazy<T>(
  create: () => T,
  dispose?: (value: T) => void | Promise<void>,
): Resource<T> {
  return { create, dispose, eager: false };
}

// Built immediately when the container is created (fail-fast at startup).
export function eager<T>(
  create: () => T,
  dispose?: (value: T) => void | Promise<void>,
): Resource<T> {
  return { create, dispose, eager: true };
}

export type Container<R extends Record<string, Resource<unknown>>> = {
  [K in keyof R]: R[K] extends Resource<infer T> ? T : never;
} & {
  // Tear down every resource that was constructed, in reverse declaration
  // order. Lazy resources never read stay untouched. Idempotent.
  dispose(): Promise<void>;
};

// Build a DI container mixing eager and lazy resources. Each field reads as its
// constructed value; eager ones are built up front (declaration order), lazy
// ones on first access. Declare in dependency order — teardown runs in reverse.
export function container<R extends Record<string, Resource<unknown>>>(
  resources: R,
): Container<R> {
  const cache = new Map<string, unknown>();
  const entries = Object.keys(resources).map(
    (key) => [key, resources[key]] as const,
  );

  const result: Record<string, unknown> = {
    async dispose() {
      // Teardown is intentionally sequential and ordered (e.g. stop a scheduler
      // before the redis it uses), so the awaits can't be parallelized.
      // oxlint-disable no-await-in-loop
      for (const [key, res] of entries.toReversed()) {
        if (!cache.has(key)) continue;
        await res.dispose?.(cache.get(key));
        cache.delete(key);
      }
      // oxlint-enable no-await-in-loop
    },
  };

  for (const [key, res] of entries) {
    Object.defineProperty(result, key, {
      enumerable: true,
      get: () => {
        if (!cache.has(key)) cache.set(key, res.create());
        return cache.get(key);
      },
    });
  }

  // Construct eager resources now, in declaration order.
  for (const [key, res] of entries) {
    if (res.eager) cache.set(key, res.create());
  }

  // oxlint-disable-next-line no-unsafe-type-assertion -- dynamic getters can't be expressed in the literal type
  return result as Container<R>;
}
