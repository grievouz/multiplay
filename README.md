# multiplay

Play many YouTube videos at once and mix them: rain, a fireplace and some jazz, each with its own volume, queue, start and end.

One Rust app: [Leptos](https://leptos.dev) on [Axum](https://github.com/tokio-rs/axum), Tailwind, and a SQLite file. There are no accounts. A cookie remembers which mixes are yours.

## Run it

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked cargo-leptos
cargo leptos watch        # http://localhost:3000, reloads on changes
```

The database is created at `data/multiplay.db`. Set `DATABASE_URL` to put it elsewhere, for example `sqlite:///var/lib/multiplay.db`.

## Release it

Pushing a version tag builds the ARM64 image and publishes it as `ghcr.io/grievouz/multiplay`, tagged with the version and `latest`:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

## Host it

Copy `compose.yml` to the server. The first time, create the data folder yourself, or Docker makes it as root and the app can't write to it:

```sh
mkdir data
docker compose pull && docker compose up -d     # the same line updates it later
```

It listens on `127.0.0.1:3080` and needs HTTPS in front, because the cookie is marked `Secure`. Everything worth backing up is in `data/`.

## Check it

```sh
cargo fmt --check
cargo clippy -p multiplay --all-targets --features ssr
cargo clippy -p multiplay --lib --features hydrate --target wasm32-unknown-unknown
cargo test -p multiplay --features ssr
```

## Find your way around

Everything is in `apps/web`:

| Path | What it does |
| --- | --- |
| `migrations/` | Database schema, applied on start |
| `src/model.rs` | Types and rules shared by server and browser |
| `src/api.rs` | Server functions, the whole API |
| `src/server/` | Database, visitor cookie, YouTube link lookup |
| `src/client/` | Browser state: the library, playback, the YouTube player wrapper |
| `src/components/` | The interface |
| `style/main.css` | Tailwind theme and the curtain |

Three things that aren't obvious:

- Players use `youtube-nocookie.com`. The regular host allows one stream per account and would pause all players but one.
- YouTube forgets its own end time after any seek, so `client/deck.rs` watches the position and moves on by itself.
- The players are `inert`. If they noticed the mouse, YouTube would show its title, buttons and suggestions on top of the video. They are also taller than what you see of them, because YouTube shows the same things for a moment after every start and jump.
