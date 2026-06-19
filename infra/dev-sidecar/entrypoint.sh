#!/bin/sh
# Session-scoped lifetime: container exists for [first SSH connect, last SSH
# disconnect]. Exits the moment the last client disconnects (no idle grace).
# A STARTUP_DEADLINE protects against orphan containers when nobody ever
# connects (laptop died between `podman run` and the first ssh attempt).
set -e

STARTUP_DEADLINE="${IDLE_TIMEOUT:-60}"   # max secs to wait for first connection
POLL_INTERVAL="${POLL_INTERVAL:-1}"

if [ -f /run/host-auth/authorized_keys ]; then
  install -m 600 -o dev -g dev /run/host-auth/authorized_keys /home/dev/.ssh/authorized_keys
  echo "entrypoint: installed authorized_keys ($(wc -l < /home/dev/.ssh/authorized_keys) keys)"
else
  echo "entrypoint: WARNING /run/host-auth/authorized_keys not mounted — no keys" >&2
fi

/usr/sbin/sshd -D -e &
SSHD_PID=$!
echo "entrypoint: sshd started (pid=$SSHD_PID), waiting up to ${STARTUP_DEADLINE}s for first connection"

# Count active SSH child processes (each connected session forks from sshd).
sessions() {
  ps -o pid,ppid 2>/dev/null | awk -v p="$SSHD_PID" '$2==p {n++} END {print n+0}'
}

# Phase 1: wait for the first connection, or give up after STARTUP_DEADLINE.
start=$(date +%s)
while kill -0 "$SSHD_PID" 2>/dev/null; do
  if [ "$(sessions)" -gt 0 ]; then
    echo "entrypoint: client connected, session-scoped mode"
    break
  fi
  if [ $(( $(date +%s) - start )) -ge "$STARTUP_DEADLINE" ]; then
    echo "entrypoint: no client connected in ${STARTUP_DEADLINE}s, shutting down"
    kill "$SSHD_PID" 2>/dev/null || true
    exit 0
  fi
  sleep "$POLL_INTERVAL"
done

# Phase 2: stay alive while at least one session is active. Allow a short
# grace period when sessions drop to 0 — this handles the probe-then-tunnel
# handoff (the cli first runs `ssh ... true` to detect readiness, which
# briefly opens-and-closes a session before the real tunnel SSH connects).
DISCONNECT_GRACE="${DISCONNECT_GRACE:-10}"
idle_start=0
while kill -0 "$SSHD_PID" 2>/dev/null; do
  if [ "$(sessions)" = "0" ]; then
    if [ "$idle_start" = "0" ]; then
      idle_start=$(date +%s)
    elif [ $(( $(date +%s) - idle_start )) -ge "$DISCONNECT_GRACE" ]; then
      echo "entrypoint: no sessions for ${DISCONNECT_GRACE}s, shutting down"
      kill "$SSHD_PID" 2>/dev/null || true
      exit 0
    fi
  else
    idle_start=0
  fi
  sleep "$POLL_INTERVAL"
done

echo "entrypoint: sshd exited, container shutting down"
