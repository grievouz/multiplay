# sshd on the compose `internal` network — lets the laptop SSH-tunnel into
# Docker's namespace and reach mysql/redis/meilisearch by service name.
# authorized_keys is bind-mounted at /run/host-auth/ and copied by entrypoint.sh
# (avoids rootless-userns + SELinux issues with mounting directly into ~/.ssh).
FROM docker.io/library/alpine:3.20

ARG GHCR_OWNER=grievouz
ARG GHCR_REPO=multiplay
ARG IMAGE_LICENSE=UNLICENSED

LABEL org.opencontainers.image.source="https://github.com/${GHCR_OWNER}/${GHCR_REPO}"
LABEL org.opencontainers.image.description="multiplay dev sidecar (sshd into compose internal network)"
LABEL org.opencontainers.image.licenses="${IMAGE_LICENSE}"

RUN apk add --no-cache openssh-server \
  && ssh-keygen -A \
  && adduser -D -s /bin/sh dev \
  && passwd -u dev \
  && mkdir -p /home/dev/.ssh \
  && chmod 700 /home/dev/.ssh \
  && chown dev:dev /home/dev/.ssh \
  && sed -i 's/^#\?PasswordAuthentication.*/PasswordAuthentication no/' /etc/ssh/sshd_config \
  && sed -i 's/^#\?PubkeyAuthentication.*/PubkeyAuthentication yes/'    /etc/ssh/sshd_config \
  && sed -i 's/^#\?PermitRootLogin.*/PermitRootLogin no/'                 /etc/ssh/sshd_config \
  && sed -i 's/^#\?AllowTcpForwarding.*/AllowTcpForwarding yes/'          /etc/ssh/sshd_config \
  && sed -i 's/^#\?GatewayPorts.*/GatewayPorts no/'                       /etc/ssh/sshd_config

COPY entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod +x /usr/local/bin/entrypoint.sh

EXPOSE 22

CMD ["/usr/local/bin/entrypoint.sh"]
