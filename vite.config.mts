/// <reference types="vitest/config" />
import { defineConfig, type Plugin, type UserConfig } from 'vite'
import type { Connect } from 'vite'
import vue from '@vitejs/plugin-vue'
import vuetify from 'vite-plugin-vuetify'
import { VitePWA } from 'vite-plugin-pwa'
import path from 'path'
import fs from 'node:fs'
import { stripMdiLegacyFontUrls } from './scripts/strip-mdi-legacy-fonts.mjs'
import { staticPublicAssets } from './scripts/public-assets.mjs'

function normalizePlugins(...items: Array<Plugin | Plugin[]>): Plugin[] {
  return items.flat()
}

function invalidUrlMiddleware(): Plugin {
  return {
    name: 'invalid-url-middleware',
    configureServer(server) {
      server.middlewares.use((req: Connect.IncomingMessage, res, next) => {
        try {
          req.url = decodeURI(req.url || '')
        } catch {
          res.statusCode = 400
          res.end('Invalid URL')
          return
        }
        next()
      })
    },
  }
}

/** Chromium/Electron only needs woff2 — drop eot/ttf/woff from the MDI build graph. */
function stripMdiLegacyFonts(): Plugin {
  return {
    name: 'strip-mdi-legacy-fonts',
    transform(code, id) {
      const normalized = id.replace(/\\/g, '/')
      if (!/materialdesignicons(\.min)?\.css/.test(normalized)) return null
      if (!normalized.includes('@mdi/font/css/')) return null

      const next = stripMdiLegacyFontUrls(code)
      if (next === code) return null
      return {code: next, map: null}
    },
  }
}

const DEMO_DATA_DIR = path.resolve(import.meta.dirname, 'demo-data')
const DEMO_SERVICE_WORKER = path.resolve(import.meta.dirname, 'src/demo/demo-sw.js')
const DEMO_HTACCESS = path.resolve(import.meta.dirname, 'src/demo/demo.htaccess')

function contentTypeFor(file: string): string {
  const ext = path.extname(file).toLowerCase()
  const types: Record<string, string> = {
    '.json': 'application/json', '.js': 'text/javascript', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg',
    '.png': 'image/png', '.webp': 'image/webp', '.gif': 'image/gif', '.mp4': 'video/mp4', '.webm': 'video/webm',
    '.mp3': 'audio/mpeg', '.m4a': 'audio/mp4', '.txt': 'text/plain',
  }
  return types[ext] || 'application/octet-stream'
}

/**
 * Website demo (MEDIA_CHIPS_DEMO=1): ships the recorded data from demo-data/ (scripts/record-demo-fixtures.mjs)
 * under /demo/ and the file-serving worker as /demo-sw.js. Range requests are left to the static host.
 */
function demoAssets(): Plugin {
  return {
    name: 'mediachips-demo-assets',
    configureServer(server) {
      server.middlewares.use((req: Connect.IncomingMessage, res, next) => {
        const pathname = (req.url || '').split('?')[0]
        let file: string | null = null
        if (pathname === '/demo-sw.js') file = DEMO_SERVICE_WORKER
        else if (pathname.startsWith('/demo/')) {
          const candidate = path.resolve(DEMO_DATA_DIR, `.${pathname.slice('/demo'.length)}`)
          if (candidate.startsWith(DEMO_DATA_DIR + path.sep)) file = candidate
        }
        if (!file || !fs.existsSync(file) || !fs.statSync(file).isFile()) return next()
        res.setHeader('Content-Type', contentTypeFor(file))
        fs.createReadStream(file).pipe(res)
      })
    },
    generateBundle() {
      this.emitFile({type: 'asset', fileName: 'demo-sw.js', source: fs.readFileSync(DEMO_SERVICE_WORKER, 'utf8')})
      // Apache hosts (shared hosting): SPA fallback and cache headers; other hosts ignore the file.
      this.emitFile({type: 'asset', fileName: '.htaccess', source: fs.readFileSync(DEMO_HTACCESS, 'utf8')})
    },
    writeBundle(options) {
      if (!fs.existsSync(path.join(DEMO_DATA_DIR, 'fixtures.json'))) {
        this.warn('demo-data/fixtures.json is missing: run `npm run demo:record` before publishing the demo.')
        return
      }
      fs.cpSync(DEMO_DATA_DIR, path.join(options.dir || 'dist-demo', 'demo'), {recursive: true})
    },
  }
}

export default defineConfig(async ({ mode }): Promise<UserConfig> => {
  for (const name of ['drive-oauth-tokens.json']) {
    if (fs.existsSync(path.resolve('public', name))) throw new Error(`Remove private OAuth data from public/${name} before starting or building MediaChips.`)
  }
  // MEDIA_CHIPS_SFW: adult API stripped from asar; UI stays for host:bundled after zip install.
  // MEDIA_CHIPS_MSSTORE: same strip + license bypass (official AppX only).
  // MEDIA_CHIPS_MAS=1 additionally stubs UI (stricter strip).
  const masBuild = String(process.env.MEDIA_CHIPS_MAS || '').trim() === '1'
  // MEDIA_CHIPS_DEMO: static website demo on recorded data, no backend (src/demo/). Always SFW.
  const demoBuild = String(process.env.MEDIA_CHIPS_DEMO || '').trim() === '1'
  const storeBuild = String(process.env.MEDIA_CHIPS_SFW || '').trim() === '1' || masBuild || demoBuild
  const msStoreBuild = String(process.env.MEDIA_CHIPS_MSSTORE || '').trim() === '1'
  const adultPackageRoot = masBuild
    ? path.resolve(import.meta.dirname, './src/plugins/sfwStub')
    : path.resolve(import.meta.dirname, './packages/plugin-adult/src')
  const stashPackageRoot = path.resolve(import.meta.dirname, './packages/plugin-stash/src')
  const jellyfinPackageRoot = path.resolve(import.meta.dirname, './packages/plugin-jellyfin/src')
  const plexPackageRoot = path.resolve(import.meta.dirname, './packages/plugin-plex/src')
  const embyPackageRoot = path.resolve(import.meta.dirname, './packages/plugin-emby/src')
  const tmdbPackageRoot = path.resolve(import.meta.dirname, './packages/plugin-tmdb/src')

  const plugins = normalizePlugins(
    vue(),
    vuetify({ autoImport: true }),
    invalidUrlMiddleware(),
    stripMdiLegacyFonts(),
    staticPublicAssets(path.resolve('public')),
    VitePWA({
      // The demo serves files through its own worker (demo-sw.js); one worker per scope.
      disable: demoBuild,
      // Manual register in src/services/registerPwa.ts — skip Electron hosts.
      injectRegister: false,
      registerType: 'autoUpdate',
      includeAssets: [
        'icons/favicon.ico',
        'icons/apple-touch-icon.png',
        'icons/android-chrome-192x192.png',
        'icons/android-chrome-512x512.png',
        'icons/icon.svg',
      ],
      manifest: {
        id: '/',
        name: 'MediaChips',
        short_name: 'MediaChips',
        description: 'Organize and play your media library from this device or your phone on the LAN.',
        start_url: '/',
        scope: '/',
        display: 'standalone',
        orientation: 'any',
        theme_color: '#9875c6',
        background_color: '#ffffff',
        icons: [
          {
            src: '/icons/android-chrome-192x192.png',
            sizes: '192x192',
            type: 'image/png',
            purpose: 'any',
          },
          {
            src: '/icons/android-chrome-512x512.png',
            sizes: '512x512',
            type: 'image/png',
            purpose: 'any',
          },
        ],
      },
      workbox: {
        // App shell + static assets only — never media or API payloads.
        globPatterns: ['**/*.{js,css,html,ico,png,svg,woff2,webmanifest}'],
        navigateFallback: 'index.html',
        navigateFallbackDenylist: [/^\/api\//, /^\/clear-cache(?:\.html)?$/],
        runtimeCaching: [
          {
            urlPattern: ({url}) => url.pathname.startsWith('/api/'),
            handler: 'NetworkOnly',
          },
        ],
      },
      devOptions: {
        enabled: false,
      },
    }),
  )

  if (demoBuild) plugins.push(demoAssets())

  if (process.env.ANALYZE === '1') {
    const { visualizer } = await import('rollup-plugin-visualizer')
    plugins.push(visualizer({
      filename: 'dist/bundle-stats.html',
      gzipSize: true,
      open: false,
    }) as Plugin)
  }

  return {
  plugins,
  define: {
    'import.meta.env.MEDIA_CHIPS_SFW': JSON.stringify(storeBuild ? 'true' : ''),
    'process.env.MEDIA_CHIPS_SFW': JSON.stringify(storeBuild ? '1' : ''),
    'import.meta.env.MEDIA_CHIPS_MSSTORE': JSON.stringify(msStoreBuild ? 'true' : ''),
    'process.env.MEDIA_CHIPS_MSSTORE': JSON.stringify(msStoreBuild ? '1' : ''),
    'import.meta.env.MEDIA_CHIPS_DEMO': JSON.stringify(demoBuild ? 'true' : ''),
  },
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
      '@shared': path.resolve(import.meta.dirname, './shared'),
      // Package root (src/) so deep imports like @mediachips/plugin-adult/components/... work.
      // MEDIA_CHIPS_MAS=1 points at noop stubs under src/plugins/sfwStub.
      '@mediachips/plugin-adult': adultPackageRoot,
      '@mediachips/plugin-stash': stashPackageRoot,
      '@mediachips/plugin-jellyfin': jellyfinPackageRoot,
      '@mediachips/plugin-plex': plexPackageRoot,
      '@mediachips/plugin-emby': embyPackageRoot,
      '@mediachips/plugin-tmdb': tmdbPackageRoot,
    },
    extensions: ['.ts', '.tsx', '.mts', '.mjs', '.js', '.jsx', '.json'],
  },

  server: {
    port: Number(process.env.VITE_DEV_SERVER_PORT || 3000),
    host: true,
    // Electron calls the backend directly on 127.0.0.1 and a configurable port (see
    // src/utils/apiBaseUrl.ts), which is a different origin than this dev server.
    headers: {
      'Content-Security-Policy': [
        "default-src 'self'",
        "script-src 'self' 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval'",
        "worker-src 'self' blob:",
        "style-src 'self' 'unsafe-inline'",
        "font-src 'self' data:",
        "img-src 'self' http://localhost:* http://127.0.0.1:* https: data: blob:",
        "media-src 'self' http://localhost:* http://127.0.0.1:* blob: data:",
        "connect-src 'self' ws: http://localhost:* http://127.0.0.1:* https://mediachips.app blob: data:",
        "frame-src 'self' blob:",
        "object-src 'none'",
        "base-uri 'none'",
      ].join('; '),
    },
    proxy: {
      '/api': {
        target: 'http://localhost:12321',
        changeOrigin: true,
      },
    },
    warmup: {
      clientFiles: [
        './src/main.ts',
        './src/App.vue',
        './src/composable/AddingMedia.ts',
        './src/composable/Watcher.ts',
        './src/pages/PageHome.vue',
        './src/layouts/LayoutItems.vue',
        './src/components/app/**/*.vue',
      ],
    },
  },
  optimizeDeps: {
    holdUntilCrawlEnd: true,
    // Pre-bundle Vuetify pieces discovered via lazy routes. Without this, Vite
    // re-optimizes mid-startup and full-reloads the Electron window (flash + spinner).
    include: [
      'vuetify',
      'vuetify/components/VAppBar',
      'vuetify/components/VBottomSheet',
      'vuetify/components/VBtnGroup',
      'vuetify/components/VDataIterator',
      'vuetify/components/VRangeSlider',
      'vuetify/components/VSkeletonLoader',
      'vuetify/components/VSlider',
      'vuetify/components/VSnackbar',
      'vuetify/components/VTable',
      'vuetify/components/VThemeProvider',
      'vuetify/components/VTreeview',
      'vuetify/components/VVirtualScroll',
    ],
  },
  base: './',
  test: {
    // Only UI code needs a DOM. Server, shared and tooling tests run in plain node, which skips creating
    // a jsdom window per file (about two thirds of the suite's CPU time before this split).
    projects: [
      {
        extends: true,
        test: {
          name: 'ui',
          environment: 'jsdom',
          include: ['src/**/*.test.{js,ts}', 'packages/**/*.test.ts'],
        },
      },
      {
        extends: true,
        test: {
          name: 'node',
          environment: 'node',
          include: [
            'shared/**/*.test.ts',
            'api/**/*.test.ts',
            'app/**/*.test.ts',
            'electron/**/*.test.ts',
            'scripts/**/*.test.{mjs,ts}',
          ],
        },
      },
    ],
    // Release validation uses node:test and runs separately in CI.
    exclude: ['**/node_modules/**', '**/.git/**', 'scripts/release.test.mjs'],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'html'],
      include: ['src/**/*.{ts,vue}', 'shared/**/*.ts', 'api/**/*.ts', 'app/**/*.ts'],
      exclude: ['**/*.test.ts', '**/*.d.ts', '**/node_modules/**'],
      thresholds: {
        statements: 9,
        branches: 6,
        functions: 7,
        lines: 9,
      },
    },
  },
  build: {
    copyPublicDir: false,
    outDir: demoBuild ? 'dist-demo' : 'dist',
    assetsDir: 'assets',
    // Production builds skip sourcemaps unless ANALYZE=1 (bundle visualizer needs them).
    sourcemap: mode !== 'production' || process.env.ANALYZE === '1',
    chunkSizeWarningLimit: 2100,

    rollupOptions: {
      output: {
        manualChunks(id: string) {
          if (id.includes('/shared/schemas/')) {
            return 'api-schemas'
          }
          if (id.includes('/src/services/apiClient')) {
            return 'api-client'
          }
          if (id.includes('/src/services/typedApi/bootstrap') || id.includes('/src/services/typedApi/auth')) {
            return 'typed-api-core'
          }
          if (id.includes('/src/services/typedApi/home')) {
            return 'typed-api-home'
          }
          if (id.includes('/src/services/typedApi/pages')) {
            return 'typed-api-pages'
          }
          if (id.includes('/src/services/typedApi/media')) {
            return 'typed-api-media'
          }
          if (id.includes('/src/services/typedApi/meta')) {
            return 'typed-api-meta'
          }
          if (id.includes('/src/services/typedApi/tasks')) {
            return 'typed-api-tasks'
          }
          if (id.includes('/src/services/typedApi/transcode')) {
            return 'typed-api-transcode'
          }
          if (id.includes('/src/services/typedApi/')) {
            return 'typed-api-core'
          }
          if (id.includes('/src/stores/items.ts')) {
            return 'items-store'
          }
          if (id.includes('/src/stores/app.ts')) {
            return 'app-store'
          }
          if (id.includes('stores/player.ts') || id.includes('stores/player.')) {
            return 'player-store'
          }
          if (id.includes('/src/services/formatUtils')) {
            return 'format-utils'
          }
          if (id.includes('WindowControls.vue')) {
            return 'window-controls'
          }
          if (
            id.includes('node_modules/vuedraggable') ||
            id.includes('node_modules/sortablejs')
          ) {
            return 'draggable-vendor'
          }
          if (id.includes('/src/i18n/en.ts')) {
            return 'locale-en'
          }
          if (/\/src\/i18n\/(ru|cn|es|de|fr|ja|pt)\.ts$/.test(id)) {
            const locale = id.match(/\/(ru|cn|es|de|fr|ja|pt)\.ts$/)?.[1]
            return locale ? `locale-${locale}` : 'locale-extra'
          }
          if (id.includes('/src/assets/Countries')) {
            return 'countries-data'
          }
          if (id.includes('/src/assets/Documentation')) {
            return 'documentation-data'
          }
          if (id.includes('/src/assets/Version_Histrory')) {
            return 'version-history-data'
          }
          if (id.includes('material-icons.json')) {
            return 'material-icons-data'
          }
          if (id.includes('vue-country-flag-next')) {
            return 'country-flag-vendor'
          }
          if (id.includes('node_modules/vue-i18n')) {
            return 'vue-i18n'
          }
          if (id.includes('node_modules/lodash')) {
            return 'lodash-vendor'
          }
          if (id.includes('node_modules/gsap')) {
            return 'gsap-vendor'
          }
          if (id.includes('node_modules/vue-advanced-cropper')) {
            return 'cropper-vendor'
          }
          if (id.includes('node_modules/vuetify')) {
            return 'vuetify-vendor'
          }
          if (
            id.includes('node_modules/vue/') ||
            id.includes('node_modules/@vue/') ||
            id.includes('node_modules/vue-router/') ||
            id.includes('node_modules/pinia/')
          ) {
            return 'vue-vendor'
          }
        },
      },
    },
  },
  }
})
