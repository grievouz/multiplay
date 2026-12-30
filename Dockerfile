FROM rust:1.100-slim-trixie AS build
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl pkg-config && rm -rf /var/lib/apt/lists/*
RUN rustup target add wasm32-unknown-unknown \
    && curl -LsSf https://github.com/leptos-rs/cargo-leptos/releases/download/v0.3.14/cargo-leptos-installer.sh | sh
WORKDIR /src
COPY . .
RUN cargo leptos build --release --bin-cargo-args=--locked --lib-cargo-args=--locked

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 multiplay \
    && install -d -o multiplay /data
WORKDIR /app
COPY --from=build /src/target/release/multiplay ./
COPY --from=build /src/target/site ./site
ENV LEPTOS_ENV=PROD \
    LEPTOS_OUTPUT_NAME=multiplay \
    LEPTOS_SITE_ADDR=0.0.0.0:3000 \
    LEPTOS_SITE_ROOT=site \
    DATABASE_URL=sqlite:///data/multiplay.db
USER multiplay
VOLUME /data
EXPOSE 3000
CMD ["./multiplay"]
