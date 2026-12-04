import {createDemoFixtureIndex, isDemoFixtureSet, type DemoConfigStore, type DemoFixtureIndex} from '@/demo/demoFixtures'
import {installDemoTransport} from '@/demo/demoTransport'
import {setNotification} from '@/services/notificationService'
import {i18n} from '@/i18n/loadLocale'

/** Where the demo build serves its recorded data (see the demo plugin in vite.config.mts). */
export const DEMO_FIXTURES_URL = '/demo/fixtures.json'
export const DEMO_SERVICE_WORKER_URL = '/demo-sw.js'

const SERVICE_WORKER_WAIT_MS = 5_000
const DEMO_CONFIG_STORAGE_KEY = 'mediaChipsDemoConfig'

/** Seen tips, language and other app config the visitor changed, kept in this browser across reloads. */
export const demoConfigStore: DemoConfigStore = {
  load() {
    const raw = window.localStorage.getItem(DEMO_CONFIG_STORAGE_KEY)
    const value: unknown = raw ? JSON.parse(raw) : null
    return value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : null
  },
  save(patch) {
    window.localStorage.setItem(DEMO_CONFIG_STORAGE_KEY, JSON.stringify(patch))
  },
}

export function createBlockedNotifier(): () => void {
  let shown = false
  return () => {
    // Explain the limits once per demo load, including background retries and later clicks.
    if (shown) return
    shown = true
    const t = i18n.global.t
    setNotification({type: 'info', title: t('demo.read_only_title'), text: t('demo.read_only_text'), timeout: 12_000})
  }
}

/** Files (thumbnails, videos) load through <img>/<video>, which only a service worker can answer. */
async function ensureDemoServiceWorker(): Promise<void> {
  if (!('serviceWorker' in navigator)) return
  try {
    await navigator.serviceWorker.register(DEMO_SERVICE_WORKER_URL, {scope: '/'})
    if (navigator.serviceWorker.controller) return
    // First visit: wait for the worker to claim the page, or thumbnails of the first screen break.
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, SERVICE_WORKER_WAIT_MS)
      navigator.serviceWorker.addEventListener('controllerchange', () => {
        clearTimeout(timer)
        resolve()
      }, {once: true})
    })
  } catch (error) {
    console.warn('[demo] service worker unavailable, files will not load:', error)
  }
}

async function loadDemoFixtures(): Promise<DemoFixtureIndex> {
  const response = await window.fetch(DEMO_FIXTURES_URL, {cache: 'no-cache'})
  if (!response.ok) throw new Error(`Demo data is missing (${response.status} ${DEMO_FIXTURES_URL})`)
  const set: unknown = await response.json()
  if (!isDemoFixtureSet(set)) throw new Error('Demo data has an unsupported format; record it again')
  return createDemoFixtureIndex(set, {configStore: demoConfigStore})
}

/**
 * Demo build only. Call synchronously before the app is created, so no request can reach a real
 * backend; await the result before mounting, so the first screen already has its files.
 */
export function startDemoMode(): Promise<void> {
  const index = loadDemoFixtures()
  const notify = createBlockedNotifier()
  installDemoTransport(index, {
    onBlocked: (method, url) => {
      console.debug(`[demo] blocked ${method} ${url}`)
      notify()
    },
    onMiss: (method, url) => console.warn(`[demo] no recorded response for ${method} ${url}`),
  })
  return Promise.all([index, ensureDemoServiceWorker()]).then(() => undefined)
}
