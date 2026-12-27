#!/bin/sh
set -eu

PUID="${PUID:-1001}"
PGID="${PGID:-1001}"

DATA_DIR="${MEDIA_CHIPS_DATA_DIR:-/data}"
mkdir -p "$DATA_DIR" "$DATA_DIR/app_storage"

owner_matches() {
  path="$1"
  uid="$(stat -c '%u' "$path")"
  gid="$(stat -c '%g' "$path")"
  [ "$uid" = "$PUID" ] && [ "$gid" = "$PGID" ]
}

# Keep a predictable non-root user for Synology / NAS volume ownership.
if [ "$(id -u)" = "0" ]; then
  CURRENT_UID="$(id -u nodejs 2>/dev/null || echo "")"
  CURRENT_GID="$(id -g nodejs 2>/dev/null || echo "")"

  if [ "$CURRENT_GID" != "$PGID" ]; then
    groupmod -o -g "$PGID" nodejs 2>/dev/null || groupadd -o -g "$PGID" nodejs
  fi

  if [ "$CURRENT_UID" != "$PUID" ]; then
    usermod -o -u "$PUID" -g "$PGID" nodejs 2>/dev/null \
      || useradd -o -u "$PUID" -g "$PGID" -M -s /usr/sbin/nologin nodejs
  fi

  # Recursive chown of a large library is expensive; skip it when /data already matches.
  if owner_matches "$DATA_DIR" && owner_matches "$DATA_DIR/app_storage"; then
    :
  else
    chown -R nodejs:nodejs "$DATA_DIR" 2>/dev/null || true
  fi

  if [ -d /app/app_storage ] && ! owner_matches /app/app_storage; then
    chown nodejs:nodejs /app/app_storage 2>/dev/null || true
  fi

  exec gosu nodejs "$@"
fi

exec "$@"
