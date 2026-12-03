import {createDemoFixtureIndex, isDemoFixtureSet, type DemoFixtureIndex} from '@/demo/demoFixtures'
import {installDemoTransport} from '@/demo/demoTransport'
import {setNotification} from '@/services/notificationService'
import {i18n} from '@/i18n/loadLocale'

/** Where the demo build serves its recorded data (see the demo plugin in vite.config.mts). */
export const DEMO_FIXTURES_URL = '/demo/fixtures.json'
export const DEMO_SERVICE_WORKER_URL = '/demo-sw.js'

const BLOCKED_TOAST_INTERVAL_MS = 4_000
const SERVICE_WORKER_WAIT_MS = 5_000

function createBlockedNotifier(): () => void {
  let lastShownAt = 0
  return () => {
    const now = Date.now()
    // One click can fire several writes; one toast is enough.
    if (now - lastShownAt < BLOCKED_TOAST_INTERVAL_MS) return
    lastShownAt = now
    const t = i18n.global.t
    setNotification({type: 'info', title: t('demo.read_only_title'), text: t('demo.read_only_text')})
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
  return createDemoFixtureIndex(set)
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
