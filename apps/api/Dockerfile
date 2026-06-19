FROM node:22-alpine

ARG GHCR_OWNER=grievouz
ARG GHCR_REPO=multiplay
ARG IMAGE_LICENSE=UNLICENSED

LABEL org.opencontainers.image.source="https://github.com/${GHCR_OWNER}/${GHCR_REPO}"
LABEL org.opencontainers.image.description="multiplay api"
LABEL org.opencontainers.image.licenses="${IMAGE_LICENSE}"

RUN npm install -g corepack@latest && corepack enable
WORKDIR /repo

# Workspace skeleton — every package.json so pnpm can compute the graph.
COPY pnpm-lock.yaml pnpm-workspace.yaml package.json .npmrc ./
COPY apps/api/package.json apps/api/
COPY apps/web/package.json apps/web/
COPY packages/db/package.json packages/db/
COPY packages/utils/package.json packages/utils/
COPY packages/analytics/package.json packages/analytics/
COPY cli/package.json cli/

RUN pnpm install --frozen-lockfile --ignore-scripts --filter @multiplay/api...

# Source for api + its workspace deps. No build step — tsx runs .ts directly.
COPY packages/db packages/db
COPY packages/utils packages/utils
COPY apps/api apps/api

ENV MULTIPLAY_API_PORT=3030
EXPOSE 3030

WORKDIR /repo/apps/api
CMD ["node", "--import", "tsx/esm", "src/index.ts"]
