# multiplay

Play many YouTube videos at once and mix them: rain, a fireplace and some jazz, each with its own volume, queue, start and end.

There are two apps:

- **The web app** (`apps/web`): [Leptos](https://leptos.dev) on [Axum](https://github.com/tokio-rs/axum), Tailwind, and a SQLite file. It shows YouTube's own player. There are no accounts. A cookie remembers which mixes are yours.
- **The Mac app** (`apps/desktop`): [GPUI](https://gpui.rs), with its own player and sound mixer. yt-dlp finds the streams, FFmpeg decodes them, and every video is brought to the same loudness.

They don't share mixes, but they do share the rules in `crates/core`.

## The Mac app

For Apple Silicon and macOS 15 or newer:

```sh
brew tap grievouz/tap
brew trust --cask grievouz/tap/multiplay
brew install --cask grievouz/tap/multiplay
```

[Releases](https://github.com/grievouz/multiplay/releases) are signed ad hoc and not notarized by Apple, so macOS may ask you to allow the app in System Settings → Privacy & Security the first time. It downloads yt-dlp when it is first opened, and keeps it current.

To build it yourself, run `brew install ffmpeg`, then `apps/desktop/bundle.sh`. The result is `target/multiplay.app`.

Mixes are kept in `~/Library/Application Support/multiplay/library.json`. For private or age-restricted videos, start it with `MULTIPLAY_BROWSER=safari` (or `chrome`) to use that browser's YouTube login.

| Path in `apps/desktop/src` | What it does |
| --- | --- |
| `ui/` | The window |
| `library.rs` | Mixes and settings, saved as JSON |
| `deck.rs` | What plays, what comes next, and repairing broken streams |
| `track.rs` | One playing video: FFmpeg's picture and sound, in sync |
| `mixer.rs` | Volume scale, even loudness and the limiter |
| `resolve.rs` | Asks yt-dlp for streams |
| `updater.rs` | Downloads yt-dlp, and new versions of it once a day |

To develop, run `cargo run --release -p multiplay-desktop` and test with `cargo test -p multiplay-desktop`. The `script` feature lets a file of clicks drive the app and take pictures, see `ui/script.rs`.

## Release

Both apps share a version. Set it in `apps/web/Cargo.toml` and `apps/desktop/Cargo.toml`, then push a tag with the same number:

```sh
git tag v0.2.0 && git push origin v0.2.0
```

That publishes the ARM64 image `ghcr.io/grievouz/multiplay` (tagged with the version and `latest`), a GitHub release with the Mac app, and the new version in [the Homebrew tap](https://github.com/grievouz/homebrew-tap).

# The web app

## Run it

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked cargo-leptos
cargo leptos watch        # http://localhost:3000, reloads on changes
```

The database is created at `data/multiplay.db`. Set `DATABASE_URL` to put it elsewhere, for example `sqlite:///var/lib/multiplay.db`.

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

Everything is in `apps/web`, except for the types and rules in `crates/core`:

| Path | What it does |
| --- | --- |
| `migrations/` | Database schema, applied on start |
| `src/api.rs` | Server functions, the whole API |
| `src/server/` | Database, visitor cookie, YouTube link lookup |
| `src/client/` | Browser state: the library, playback, the YouTube player wrapper |
| `src/components/` | The interface |
| `style/main.css` | Tailwind theme and the curtain |

Three things that aren't obvious:

- Players use `youtube-nocookie.com`. The regular host allows one stream per account and would pause all players but one.
- YouTube forgets its own end time after any seek, so `client/deck.rs` watches the position and moves on by itself.
- The players are `inert`. If they noticed the mouse, YouTube would show its title, buttons and suggestions on top of the video. They are also taller than what you see of them, because YouTube shows the same things for a moment after every start and jump.
