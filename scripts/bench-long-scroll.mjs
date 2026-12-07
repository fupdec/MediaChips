/** Read-only long-scroll comparison on a running real library; never starts processing or saves settings.
 * Capture the pre-edit transformed LayoutItems.vue using --snapshot first.
 * node scripts/bench-long-scroll.mjs --snapshot
 * node scripts/bench-long-scroll.mjs --runs 3 --count 1200
 * node scripts/bench-long-scroll.mjs --view 2 --runs 1 --count 1200 --sort-id
 */
import {chromium} from '@playwright/test'
import {createHash} from 'node:crypto'
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs'
import {join} from 'node:path'
import assert from 'node:assert/strict'
const args = process.argv.slice(2)
const opt = (name, fallback) => args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback
const origin = opt('origin', 'http://127.0.0.1:3000')
const backend = opt('backend', 'http://127.0.0.1:12321')
const mediaTypeId = Number(opt('media-type', '1'))
const out = opt('out', '/tmp/mediachips-long-scroll')
const runs = Number(opt('runs', '3'))
const target = Number(opt('count', '1200'))
mkdirSync(out, {recursive: true})
const snapshotPath = join(out, 'before-layout.js')
if (args.includes('--snapshot')) {
  const response = await fetch(origin + '/src/layouts/LayoutItems.vue')
  assert.ok(response.ok)
  writeFileSync(snapshotPath, await response.text())
  process.exit(0)
}
const before = existsSync(snapshotPath) ? readFileSync(snapshotPath, 'utf8') : null
const criteria = {mediaTypeId, metaId: null, tagId: null, tabId: null}
const settingResponse = await fetch(backend + '/api/PageSetting/find', {
  method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(criteria),
})
const setting = await settingResponse.json()
if (!settingResponse.ok || !setting?.filterId) throw new Error('An existing saved page/filter context is required')
assert.equal(Number(setting.limit), 101, 'This benchmark requires existing infinite-scroll settings')
const view = Number(opt('view', '1'))
assert.ok([1, 2, 5].includes(view), 'Supported views: 1 (cards), 2 (timeline), 5 (list)')
const browserSetting = {
  ...setting,
  view,
  ...(args.includes('--sort-id') ? {sortBy: 'id', sortDir: 'asc'} : {}),
}
assert.equal(Number(browserSetting.view), view, 'Browser page setting must use the requested view')
assert.notEqual(browserSetting.sortBy, 'shuffle', 'Pass --sort-id for stable browser-only sorting')
const filterResponse = await fetch(backend + `/api/SavedFilter/${setting.filterId}`)
const filter = await filterResponse.json()
if (!filterResponse.ok || filter.name != null || filter.deletedAt
  || Object.entries(criteria).some(([key, value]) => filter[key] !== value)) throw new Error('Saved filter context mismatch')

const browser = await chromium.launch()
const results = []
try {
  for (let run = 0; run < runs; run++) {
    for (const variant of args.includes('--variant') ? [opt('variant', 'after')] : before ? (run % 2 ? ['after', 'before'] : ['before', 'after']) : ['current']) {
      const context = await browser.newContext({viewport: {width: 1440, height: 900}})
      const blocked = new Set()
      let closing = false
      if (variant === 'before') await context.route('**/src/layouts/LayoutItems.vue*', route =>
        new URL(route.request().url()).searchParams.has('vue') ? route.continue() : route.fulfill({contentType: 'text/javascript', body: before}))
      await context.route(url => /^\/api\//i.test(url.pathname), async route => {
        const request = route.request()
        const url = new URL(request.url())
        const path = url.pathname.toLowerCase().replace(/\/$/, '')
        const read = async () => {
          try {
            const response = await route.fetch({url: backend + url.pathname + url.search})
            await route.fulfill({response})
          } catch (error) {
            if (!closing) throw error
          }
        }
        if (path === '/api/pagesetting' && request.method() === 'POST') {
          const query = request.postDataJSON()
          if (Object.entries(criteria).some(([key, value]) => (query[key] ?? null) !== value)) throw new Error('Unexpected page context')
          return route.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify([browserSetting, false])})
        }
        if (path === '/api/savedfilter/findorcreatehydrated') {
          const query = request.postDataJSON()
          if (query.name != null || Object.entries(criteria).some(([key, value]) => (query[key] ?? null) !== value)) throw new Error('Unexpected filter context')
          // Preflight above proved this exact unnamed context already exists.
          return read()
        }
        if (['GET', 'HEAD', 'OPTIONS'].includes(request.method())
          || request.method() === 'POST' && /\/(items|basics|ids|find|findall|findallhydrated|folderbrowse|bypaths|list|categoryorders|check-file|check-files|get-file|checkdataformigratefromlowdb|copy-paths)$/.test(path)) return read()
        blocked.add(request.method() + ' ' + path)
        return route.fulfill({status: 200, contentType: 'application/json', body: '[1]'})
      })
      const page = await context.newPage()
      const errors = []
      page.on('pageerror', e => errors.push(e.message))
      const cdp = await context.newCDPSession(page)
      await cdp.send('Performance.enable')
      await page.goto(`${origin}/media?mediaTypeId=${mediaTypeId}`, {waitUntil: 'domcontentloaded'})
      try { await page.waitForSelector('.items-page-grid .item', {timeout: 60000}) }
      catch {
        const status = await page.evaluate(() => ({path: location.pathname, roots: document.querySelectorAll('.items-page-grid').length,
          cards: document.querySelectorAll('.item').length, dialogs: document.querySelectorAll('.v-overlay--active').length}))
        throw new Error(JSON.stringify({variant, errors, status, blocked: [...blocked]}))
      }
      // All store changes below are confined to this disposable browser context.
      const state = () => page.evaluate(async () => {
        const {useItemsStore} = await import('/src/stores/items.ts')
        const store = useItemsStore()
        return {loaded: store.itemsOnPage.length, total: store.totalFiltered, ids: store.itemsOnPage.map(i => i.id)}
      })
      const sample = async label => {
        await cdp.send('HeapProfiler.collectGarbage')
        const metrics = (await cdp.send('Performance.getMetrics')).metrics
        const heap = metrics.find(m => m.name === 'JSHeapUsedSize').value
        const dom = await cdp.send('Memory.getDOMCounters')
        return {label, ...(await state()), heapBytes: heap, domNodes: dom.nodes, listeners: dom.jsEventListeners,
          ...await page.evaluate(() => ({elements: document.querySelectorAll('*').length,
            liveCards: document.querySelectorAll('.items-page-grid .item_wrapper').length,
            shells: document.querySelectorAll('.retained-item').length,
            scrollTop: document.querySelector('.main-scroll').scrollTop,
            scrollHeight: document.querySelector('.main-scroll').scrollHeight,
            geometry: [...document.querySelector('.items-page-grid').children].slice(0,8).map(el => {
              const item = el.matches('.item') ? el : el.querySelector('.item')
              const r = el.getBoundingClientRect(), i = item?.getBoundingClientRect()
              return {x:r.x,y:r.y,w:r.width,h:r.height,itemWidth:i?.width,itemHeight:i?.height,
                previewHeight:item?.querySelector('.item_preview')?.getBoundingClientRect().height,
                descriptionHeight:item?.querySelector('.description')?.getBoundingClientRect().height}
            })}))}
      }
      await page.waitForTimeout(1000)
      const checkpoints = [await sample('initial')]
      let previous = 0, stalled = 0
      for (let step = 0; step < 150; step++) {
        const current = await state()
        if (current.loaded >= target || current.loaded >= current.total) break
        await page.locator('.main-scroll').evaluate(el => { el.scrollTop = el.scrollHeight })
        await page.waitForTimeout(350)
        const next = await state()
        stalled = next.loaded === previous ? stalled + 1 : 0
        previous = next.loaded
        if (stalled > 10) throw new Error('Infinite scroll stopped before target: ' + next.loaded)
        if (next.loaded >= checkpoints.length * 300) checkpoints.push(await sample('scroll-' + next.loaded))
      }
      await page.waitForTimeout(800)
      const bottom = await sample('bottom')
      assert.ok(bottom.loaded >= Math.min(target, bottom.total), 'Did not reach the requested library depth')
      // Test return to actual earlier cards and a full reversal, retaining their document offsets.
      const loadedHash = createHash('sha256').update(JSON.stringify(bottom.ids)).digest('hex')
      const anchors = []
      for (const fraction of [.5, .1, 0, .8, 0]) {
        const observation = await page.evaluate(fraction => {
          const root = document.querySelector('.main-scroll')
          root.scrollTop = fraction * (root.scrollHeight - root.clientHeight)
          const top = root.getBoundingClientRect().top
          const cards = [...document.querySelectorAll('.items-page-grid .item[data-item-id]')]
          const card = cards.find(el => { const r = el.getBoundingClientRect(); return r.top >= top && r.top < top + root.clientHeight })
          return {id: card?.dataset.itemId, top: card?.getBoundingClientRect().top, scrollTop: root.scrollTop, height: root.scrollHeight}
        }, fraction)
        await page.waitForTimeout(600)
        const restored = await page.evaluate(id => {
          const card = document.querySelector('.item[data-item-id="' + id + '"]')
          return {top: card?.getBoundingClientRect().top, content: !!card?.querySelector('.item_wrapper'), height: document.querySelector('.main-scroll').scrollHeight}
        }, observation.id)
        anchors.push({fraction, drift: Math.abs(restored.top - observation.top), heightDrift: Math.abs(restored.height - observation.height), restored: restored.content})
      }
      const returned = await sample('returned')
      let interactions
      if (args.includes('--verify-interactions')) {
        const beforeResizeHeight = returned.scrollHeight
        await page.setViewportSize({width: 1150, height: 900})
        await page.waitForTimeout(1200)
        await page.setViewportSize({width: 1440, height: 900})
        await page.waitForTimeout(1200)
        const heightAfterResize = await page.locator('.main-scroll').evaluate(el => el.scrollHeight)
        assert.ok(Math.abs(heightAfterResize - beforeResizeHeight) <= 1, 'Stale heights after resizing back: ' + JSON.stringify({beforeResizeHeight, heightAfterResize}))
        const toggle = page.locator('.items-page-grid .nested-tags__toggle').first()
        let expandedPreserved = null
        if (await toggle.count()) {
          await toggle.click()
          assert.equal(await toggle.getAttribute('aria-expanded'), 'true')
          const id = await toggle.evaluate(el => el.closest('.item').dataset.itemId)
          await page.locator('.main-scroll').evaluate(el => { el.scrollTop = (el.scrollHeight - el.clientHeight) * .65 })
          await page.waitForTimeout(750)
          await page.locator('.main-scroll').evaluate(el => { el.scrollTop = 0 })
          await page.waitForTimeout(750)
          expandedPreserved = await page.locator('.item[data-item-id="' + id + '"] .nested-tags__toggle').getAttribute('aria-expanded') === 'true'
          assert.equal(expandedPreserved, true, 'Expanded metadata was lost')
        }
        interactions = {heightAfterResize, beforeResizeHeight, expandedPreserved}
      }
      const result = {run: run + 1, variant, loaded: bottom.loaded, total: bottom.total, loadedHash,
        checkpoints: [...checkpoints, bottom, returned].map(({ids: _ids, ...rest}) => rest), anchors, interactions, errors, blocked: [...blocked]}
      const paired = results.find(row => row.run === result.run && row.variant !== variant)
      if (paired) assert.equal(result.loadedHash, paired.loadedHash, 'The compared runs loaded different cards')
      results.push(result)
      writeFileSync(join(out, 'partial-results.json'), JSON.stringify(results, null, 2))
      console.log(JSON.stringify({...result, checkpoints: result.checkpoints.map(({geometry: _geometry, ...sample}) => sample)}))
      assert.deepEqual(errors, [])
      assert.ok(anchors.every(a => a.restored && a.drift <= 1 && a.heightDrift <= 1), 'Scroll anchor or height changed')
      closing = true
      await context.close()
    }
  }
} finally { await browser.close() }
writeFileSync(join(out, 'results.json'), JSON.stringify({date: new Date().toISOString(), runs, target, view,
  sort: {by: browserSetting.sortBy, direction: browserSetting.sortDir, browserOnlyOverride: args.includes('--sort-id')},
  method: 'Real Item.vue and real library, incremental infinite scroll, fresh Chromium contexts, routed read-only API, forced GC before samples; JS heap excludes image/GPU/native memory', results}, null, 2))
