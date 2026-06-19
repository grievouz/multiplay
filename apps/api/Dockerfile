FROM node:22-alpine

ARG GHCR_OWNER=grievouz
ARG GHCR_REPO=multiplay
ARG IMAGE_LICENSE=UNLICENSED
ARG MULTIPLAY_API_PORT=3030

LABEL org.opencontainers.image.source="https://github.com/${GHCR_OWNER}/${GHCR_REPO}"
LABEL org.opencontainers.image.description="multiplay api"
LABEL org.opencontainers.image.licenses="${IMAGE_LICENSE}"

WORKDIR /app

COPY package.json server.mjs ./

ENV MULTIPLAY_API_PORT=${MULTIPLAY_API_PORT}
EXPOSE ${MULTIPLAY_API_PORT}

CMD ["node", "server.mjs"]
