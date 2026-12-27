# Debian (glibc), not Alpine (musl): onnxruntime-node ships glibc-only prebuilt
# binaries, so built-in CLIP search and face detection cannot load on musl.
FROM node:26-bookworm-slim AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends python3 make g++ rsync \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# file: packages/* must exist before npm ci (local plugin deps)
COPY package*.json ./
COPY packages/plugin-adult/package.json ./packages/plugin-adult/
COPY packages/plugin-stash/package.json ./packages/plugin-stash/
COPY packages/plugin-jellyfin/package.json ./packages/plugin-jellyfin/
COPY packages/plugin-plex/package.json ./packages/plugin-plex/
COPY packages/plugin-emby/package.json ./packages/plugin-emby/
COPY packages/plugin-tmdb/package.json ./packages/plugin-tmdb/
RUN npm ci --ignore-scripts

COPY . .

RUN node scripts/compile.mjs backend \
    && npm rebuild better-sqlite3 \
    && npx vite build

FROM node:26-bookworm-slim AS runner

RUN apt-get update \
    && apt-get install -y --no-install-recommends ffmpeg tini gosu ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY package*.json ./
COPY packages/plugin-adult/package.json ./packages/plugin-adult/
COPY packages/plugin-stash/package.json ./packages/plugin-stash/
COPY packages/plugin-jellyfin/package.json ./packages/plugin-jellyfin/
COPY packages/plugin-plex/package.json ./packages/plugin-plex/
COPY packages/plugin-emby/package.json ./packages/plugin-emby/
COPY packages/plugin-tmdb/package.json ./packages/plugin-tmdb/
# Skip a second native rebuild here: under QEMU arm64, `npm rebuild better-sqlite3`
# intermittently dies with SIGILL (exit 132). Reuse the builder binary instead.
# Prune in this layer: a later rm would leave the deleted files in the image.
# UI packages are already in dist/. Distro ffmpeg is used via FFMPEG_PATH/FFPROBE_PATH.
RUN npm ci --omit=dev --ignore-scripts \
    && rm -rf \
      packages/*/node_modules \
      node_modules/ffmpeg-static \
      node_modules/ffprobe-static \
      node_modules/@mdi \
      node_modules/@vue \
      node_modules/chart.js \
      node_modules/dayjs \
      node_modules/electron-updater \
      node_modules/gsap \
      node_modules/hls.js \
      node_modules/mitt \
      node_modules/path-browserify \
      node_modules/pinia \
      node_modules/vue \
      node_modules/vue-advanced-cropper \
      node_modules/vue-chartjs \
      node_modules/vue-country-flag-next \
      node_modules/vue-i18n \
      node_modules/vue-router \
      node_modules/vuedraggable \
      node_modules/vuetify

COPY --from=builder /app/node_modules/better-sqlite3 ./node_modules/better-sqlite3
# Runtime JS lives in .backend-build (no source-tree copy-back).
COPY --from=builder /app/.backend-build ./.backend-build
# SQL migrations are not emitted by tsc — resolve via projectPath('api','db','migrations-drizzle').
COPY --from=builder /app/api/db/migrations-drizzle ./api/db/migrations-drizzle
COPY --from=builder /app/dist ./dist
COPY --from=builder /app/public ./public
COPY scripts/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

# Prefer the distro ffmpeg / ffprobe over the bundled ffmpeg-static / ffprobe-static.
ENV FFMPEG_PATH=/usr/bin/ffmpeg \
    FFPROBE_PATH=/usr/bin/ffprobe \
    NODE_ENV=production \
    MEDIA_CHIPS_ALLOW_LAN=1 \
    MEDIA_CHIPS_DATA_DIR=/data \
    PUID=1001 \
    PGID=1001

# Leave /app root-owned and world-readable: a recursive chown would copy the tree into a new layer.
RUN chmod +x /usr/local/bin/docker-entrypoint.sh \
    && mkdir -p /app/app_storage /data \
    && groupadd -g 1001 nodejs \
    && useradd -u 1001 -g nodejs -M -s /usr/sbin/nologin nodejs \
    && chown nodejs:nodejs /app/app_storage /data

EXPOSE 12321

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:12321/api/health').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"

ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/docker-entrypoint.sh"]
CMD ["node", ".backend-build/app/server.js"]
