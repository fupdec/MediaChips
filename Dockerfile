# Debian (glibc), not Alpine (musl): onnxruntime-node ships glibc-only prebuilt
# binaries, so built-in CLIP search and face detection cannot load on musl.
FROM node:22-bookworm-slim AS builder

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

FROM node:22-bookworm-slim AS runner

# Debian's ffmpeg depends on libGL, which pulls in Mesa's OpenGL drivers with LLVM and z3
# (about 160 MB). The drivers are loaded at run time only to open a GL context, and the
# server never does that; ffmpeg does not link to them. Skip the files, not the packages:
# removing the packages would leave apt with broken dependencies.
RUN printf 'path-exclude %s\n' \
      '/usr/lib/*/dri/*' \
      '/usr/lib/*/libLLVM*' \
      '/usr/lib/*/libz3.so*' \
      > /etc/dpkg/dpkg.cfg.d/mediachips-no-mesa \
    && apt-get update \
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
# The second list is what only those packages pulled in (vite comes from vuetify's optional
# peer), plus type declarations. typescript stays: it is a peer of node-llama-cpp.
# scripts/docker-runtime-prune.test.mjs fails if the server starts to need one of these.
# Then native binaries for other platforms. sharp's wasm build stays on x64: sharp falls back
# to it on CPUs without x86-64-v2 (old NAS boxes, some VMs).
# onnxruntime-web cannot go completely: @xenova/transformers imports it statically, although
# in Node it runs on onnxruntime-node. Keep only its Node entry, without WASM and browser
# builds. transformers/dist is the browser bundle; Node loads src/.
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
      node_modules/vuetify \
    && rm -rf \
      node_modules/@babel \
      node_modules/@derhuerst \
      node_modules/@intlify \
      node_modules/@jridgewell \
      node_modules/@kurkle \
      node_modules/@oxc-project \
      node_modules/@rolldown \
      node_modules/@types \
      node_modules/@vuetify \
      node_modules/argparse \
      node_modules/birpc \
      node_modules/buffer-from \
      node_modules/builder-util-runtime \
      node_modules/caseless \
      node_modules/classnames \
      node_modules/concat-stream \
      node_modules/csstype \
      node_modules/debounce \
      node_modules/easy-bem \
      node_modules/entities \
      node_modules/env-paths \
      node_modules/estree-walker \
      node_modules/fdir \
      node_modules/hookable \
      node_modules/http-response-object \
      node_modules/js-yaml \
      node_modules/lazy-val \
      node_modules/lightningcss \
      node_modules/lodash.escaperegexp \
      node_modules/lodash.isequal \
      node_modules/magic-string \
      node_modules/nanoid \
      node_modules/nostics \
      node_modules/parse-cache-control \
      node_modules/perfect-debounce \
      node_modules/picocolors \
      node_modules/postcss \
      node_modules/progress \
      node_modules/rolldown \
      node_modules/sortablejs \
      node_modules/source-map-js \
      node_modules/tiny-typed-emitter \
      node_modules/tinyglobby \
      node_modules/typedarray \
      node_modules/undici-types \
      node_modules/upath \
      node_modules/vite \
      node_modules/vite-plugin-vuetify \
    && rm -rf \
      node_modules/@xenova/transformers/dist \
    && find node_modules/onnxruntime-web -type f \
      ! -path node_modules/onnxruntime-web/package.json \
      ! -path node_modules/onnxruntime-web/dist/ort-web.node.js \
      -delete \
    && find node_modules/onnxruntime-web -type d -empty -delete \
    && test -f node_modules/onnxruntime-web/dist/ort-web.node.js \
    && find node_modules/.bin -xtype l -delete \
    && arch="$(node -p process.arch)" \
    && test -f "node_modules/onnxruntime-node/bin/napi-v3/linux/$arch/onnxruntime_binding.node" \
    && find node_modules/onnxruntime-node/bin/napi-v3 -mindepth 2 -maxdepth 2 -type d \
      ! -path "*/linux/$arch" -exec rm -rf {} + \
    && rm -rf node_modules/@img/sharp-linuxmusl-* node_modules/@img/sharp-libvips-linuxmusl-* \
    && if [ "$arch" != x64 ]; then rm -rf node_modules/@img/sharp-wasm32; fi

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
