FROM node:22-alpine AS build

ARG GHCR_OWNER=grievouz
ARG GHCR_REPO=multiplay
ARG IMAGE_LICENSE=UNLICENSED

LABEL org.opencontainers.image.source="https://github.com/${GHCR_OWNER}/${GHCR_REPO}"
LABEL org.opencontainers.image.description="multiplay web"
LABEL org.opencontainers.image.licenses="${IMAGE_LICENSE}"

RUN npm install -g corepack@latest && corepack enable
WORKDIR /repo

# Workspace skeleton first so the install layer caches across source edits.
# pnpm needs every package.json to compute the graph.
COPY pnpm-lock.yaml pnpm-workspace.yaml package.json .npmrc ./
COPY apps/web/package.json apps/web/
COPY apps/api/package.json apps/api/
COPY packages/analytics/package.json packages/analytics/
COPY packages/db/package.json packages/db/
COPY packages/utils/package.json packages/utils/
COPY cli/package.json cli/

# --ignore-scripts skips cli's Bun postinstall (not needed for the web build).
# Trailing `pkg...` selects pkg + its dependencies.
RUN pnpm install --frozen-lockfile --ignore-scripts --filter @multiplay/web...

COPY apps/web apps/web

# vite.config.ts uses vite's loadEnv (not @multiplay/env), so no .env load needed.
RUN pnpm --filter @multiplay/web build

FROM caddy:2-alpine

ARG MULTIPLAY_WEB_PORT=8080

COPY --from=build /repo/apps/web/dist /srv
COPY apps/web/Caddyfile /etc/caddy/Caddyfile

ENV MULTIPLAY_WEB_PORT=${MULTIPLAY_WEB_PORT}
EXPOSE ${MULTIPLAY_WEB_PORT}
