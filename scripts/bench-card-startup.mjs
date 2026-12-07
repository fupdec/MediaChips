#!/usr/bin/env node
/** Profile the running real-library UI without saving settings or starting processing jobs.
 * node scripts/bench-card-startup.mjs --out /tmp/card-startup --runs 5
 * --snapshot saves transformed modules before edits; later runs alternate frozen/current code.
 * Existing page/filter contexts are required: this script never creates defaults.
 */
import {chromium} from '@playwright/test'
import {createHash} from 'node:crypto'
import {mkdirSync, readFileSync, writeFileSync, existsSync} from 'node:fs'
import {join} from 'node:path'

const args = process.argv.slice(2)
const opt = (name, fallback) => args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback
const origin = opt('origin', 'http://127.0.0.1:3000')
const backend = opt('backend', 'http://127.0.0.1:12321')
const mediaTypeId = Number(opt('media-type', '1'))
const out = opt('out', '/tmp/mediachips-card-startup')
const runs = Number(opt('runs', '5'))
const modules = ['/src/composable/useItemsPageInit.ts', '/src/composable/useAppBootstrap.ts', '/src/components/app/Dialogs.vue']
mkdirSync(out, {recursive: true})
const snapshotPath = join(out, 'before-modules.json')
if (args.includes('--snapshot')) {
  const snapshot = {}
  for (const path of modules) {
    const response = await fetch(origin + path)
    if (!response.ok) throw new Error(`Cannot snapshot ${path}`)
    snapshot[path] = await response.text()
  }
  writeFileSync(snapshotPath, JSON.stringify(snapshot))
}
const beforeModules = existsSync(snapshotPath) ? JSON.parse(readFileSync(snapshotPath, 'utf8')) : null
const criteria = {mediaTypeId, metaId: null, tagId: null, tabId: null}
const settingResponse = await fetch(backend + '/api/PageSetting/find', {
  method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(criteria),
})
const setting = await settingResponse.json()
if (!settingResponse.ok || !setting?.filterId) throw new Error('An existing saved page/filter context is required')
const filterResponse = await fetch(backend + `/api/SavedFilter/${setting.filterId}`)
const filter = await filterResponse.json()
if (!filterResponse.ok || filter.name != null || filter.deletedAt
  || Object.entries(criteria).some(([key, value]) => filter[key] !== value)) throw new Error('Saved filter context mismatch')

const browser = await chromium.launch()
const results = []
try {
  for (let run = 0; run < runs; run++) {
    // Alternate order to reduce bias from background activity and warming of the backend.
    const variants = beforeModules ? (run % 2 ? ['after', 'before'] : ['before', 'after']) : ['current']
    for (const variant of variants) {
      const context = await browser.newContext({viewport: {width: 1440, height: 900}})
      const blocked = new Set()
      if (variant === 'before') {
        await context.route('**/src/**', async route => {
          const code = beforeModules[new URL(route.request().url()).pathname]
          return code ? route.fulfill({contentType: 'text/javascript', body: code}) : route.continue()
        })
      }
      await context.route('**/api/**', async route => {
        const request = route.request()
        const path = new URL(request.url()).pathname.toLowerCase().replace(/\/$/, '')
        if (path === '/api/pagesetting' && request.method() === 'POST') {
          const query = request.postDataJSON()
          if (Object.entries(criteria).some(([key, value]) => (query[key] ?? null) !== value)) throw new Error('Unexpected page context')
          const response = await route.fetch({url: request.url().replace(/\/$/, '') + '/find'})
          const row = await response.json()
          if (!row) throw new Error('Missing saved settings')
          return route.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify([row, false])})
        }
        if (path === '/api/savedfilter/findorcreatehydrated') {
          const query = request.postDataJSON()
          if (query.name != null || Object.entries(criteria).some(([key, value]) => (query[key] ?? null) !== value)) throw new Error('Unexpected filter context')
          // Preflight above proved this exact unnamed context already exists.
          return route.continue()
        }
        if (['GET', 'HEAD', 'OPTIONS'].includes(request.method())
          || request.method() === 'POST' && /\/(items|basics|ids|find|findall|findallhydrated|folderbrowse|bypaths|list|categoryorders|check-file|check-files|get-file|checkdataformigratefromlowdb|copy-paths)$/.test(path)) return route.continue()
        blocked.add(request.method() + ' ' + path)
        return route.fulfill({status: 200, contentType: 'application/json', body: '[1]'})
      })
      await context.addInitScript(() => {
        performance.setResourceTimingBufferSize(10000)
        window.__cardStartup = {firstCard: null, firstPoster: null, viewportPosters: null, visible: 0, marks: {}, longTasks: []}
        const data = window.__cardStartup
        new PerformanceObserver(list => {
          for (const e of list.getEntries()) data.longTasks.push({at: e.startTime, ms: e.duration})
        }).observe({type: 'longtask', buffered: true})
        const visible = el => {
          const r = el.getBoundingClientRect()
          const root = document.querySelector('.main-scroll')?.getBoundingClientRect()
          return root && r.width > 0 && r.height > 0 && r.bottom > Math.max(root.top, 80)
            && r.top < root.bottom && r.right > root.left && r.left < root.right
        }
        let signature = '', stableSince = 0, candidate = null
        function sample() {
          const time = performance.now()
          for (const [name, selector] of [['shell', '.app-main-layout'], ['content', '.main-scroll']]) {
            if (!data.marks[name] && document.querySelector(selector)) data.marks[name] = time
          }
          const cards = [...document.querySelectorAll('.item')].filter(visible)
          if (cards.length && data.firstCard === null) data.firstCard = time
          const nextSignature = cards.map(el => el.dataset.itemId).join(',')
          if (signature !== nextSignature) { signature = nextSignature; stableSince = time; candidate = null }
          const images = cards.flatMap(el => [...el.querySelectorAll('img')].filter(visible))
          const loaded = images.filter(el => el.complete && el.naturalWidth > 0 && getComputedStyle(el).visibility !== 'hidden')
          if (loaded.length && data.firstPoster === null) data.firstPoster = time
          data.visible = cards.length
          if (cards.length && images.length >= cards.length && loaded.length === images.length) {
            candidate ??= time
            if (time - stableSince > 200) {
              data.viewportPosters = candidate
              requestAnimationFrame(() => { data.ready = true })
              return
            }
          } else candidate = null
          setTimeout(() => requestAnimationFrame(sample), 40)
        }
        requestAnimationFrame(sample)
      })
      const page = await context.newPage()
      const errors = []
      let firstQueryHash = null
      page.on('pageerror', e => errors.push(e.name))
      page.on('request', request => {
        if (new URL(request.url()).pathname.toLowerCase().replace(/\/$/, '') === '/api/media/items' && firstQueryHash === null) {
          firstQueryHash = createHash('sha256').update(request.postData() || '').digest('hex')
        }
      })
      await page.goto(`${origin}/media?mediaTypeId=${mediaTypeId}`, {waitUntil: 'domcontentloaded'})
      await page.waitForFunction(() => window.__cardStartup?.ready, null, {timeout: 30000})
      await page.waitForTimeout(500)
      const data = await page.evaluate(() => ({
        ...window.__cardStartup,
        ids: [...document.querySelectorAll('.item')].map(el => el.dataset.itemId),
        resources: performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname.startsWith('/api/'))
          .map(e => ({path: new URL(e.name).pathname, start: e.startTime, end: e.responseEnd, ms: e.duration, bytes: e.transferSize})),
        scrollHeight: document.querySelector('.main-scroll')?.scrollHeight,
      }))
      const idsHash = createHash('sha256').update(JSON.stringify(data.ids)).digest('hex')
      const result = {...data, ids: undefined, idsHash, firstQueryHash, mounted: data.ids.length, variant, run: run + 1, errors, blocked: [...blocked]}
      if (args.includes('--scroll')) {
        await page.evaluate(() => {
          window.__scrollPerf = {frames: [], active: true}
          let last = null
          function frame(time) {
            if (!window.__scrollPerf.active) return
            if (last !== null) window.__scrollPerf.frames.push(time - last)
            last = time
            requestAnimationFrame(frame)
          }
          requestAnimationFrame(frame)
        })
        const area = await page.locator('.main-scroll').boundingBox()
        await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
        const positions = []
        for (let i = 0; i < 20; i++) {
          await page.mouse.wheel(0, i < 10 ? 160 : -160)
          await page.waitForTimeout(180)
          positions.push(await page.locator('.main-scroll').evaluate(el => el.scrollTop))
        }
        const frames = await page.evaluate(() => {
          window.__scrollPerf.active = false
          return window.__scrollPerf.frames.sort((a, b) => a - b)
        })
        if (Math.max(...positions) < 500) throw new Error('Wheel did not move the grid')
        result.scroll = {maxTop: Math.max(...positions), endTop: positions.at(-1), p95: frames[Math.floor(frames.length * .95)], maxFrame: frames.at(-1), over33: frames.filter(ms => ms > 33.4).length}
      }
      if (args.includes('--verify-dialogs') && run === 0) {
        // Invoke the same shell commands as toolbar/hotkeys; never submit forms.
        await page.evaluate(async () => {
          const {useAppShell} = await import('/src/composable/appShell.ts')
          useAppShell().showKeyboardShortcuts()
        })
        await page.locator('.shortcuts-dialog').waitFor({state: 'visible'})
        await page.keyboard.press('Escape')
        await page.locator('.shortcuts-dialog').waitFor({state: 'hidden'})
        await page.evaluate(async () => {
          const {useAppShell} = await import('/src/composable/appShell.ts')
          useAppShell().showAddMediaDialog()
        })
        await page.locator('.media-adding-dialog').waitFor({state: 'visible'})
        await page.locator('.media-adding-dialog .dialog-header__close').click()
        await page.locator('.media-adding-dialog').waitFor({state: 'hidden'})
        await page.evaluate(async () => {
          const {useAppStore} = await import('/src/stores/app.ts')
          useAppStore().isLocked = true
        })
        await page.locator('.v-overlay--active input[type="password"]').waitFor({state: 'visible'})
        await page.evaluate(async () => {
          const {useAppStore} = await import('/src/stores/app.ts')
          useAppStore().isLocked = false
        })
        await page.locator('.v-overlay--active input[type="password"]').waitFor({state: 'hidden'})
        result.dialogsVerified = ['keyboard shortcuts', 'add media', 'login']
      }
      results.push(result)
      console.log(JSON.stringify({...result, resources: undefined, longTasks: undefined}))
      await context.close()
    }
  }
} finally {
  await browser.close()
}
writeFileSync(join(out, opt('label', 'results') + '.json'), JSON.stringify({
  date: new Date().toISOString(), viewport: [1440, 900], browser: 'headless Chromium',
  cache: 'Fresh browser contexts; routing disables HTTP cache; backend and OS caches warm',
  setting: {view: setting.view, size: setting.size, limit: setting.limit, sortBy: setting.sortBy, sortDir: setting.sortDir},
  results,
}, null, 2))
