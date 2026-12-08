#!/usr/bin/env node
/**
 * Reproducible Electron desktop RSS after scrolling a fixed number of media cards.
 *
 * Manual wheel scrolling is not comparable across runs — this drives the real Electron
 * window over CDP until `itemsOnPage.length` reaches `--count`, returns to top, then
 * samples process RSS via bench-desktop-memory.mjs.
 *
 *   MEDIA_CHIPS_CDP_PORT=9222 npm run electron
 *   node scripts/bench-desktop-scroll-memory.mjs --count 600
 *   node scripts/bench-desktop-scroll-memory.mjs --count 1200 --cdp 9222 --media-type 1
 *
 * Requires: macOS, Electron started with MEDIA_CHIPS_CDP_PORT (or --remote-debugging-port),
 * infinite-scroll media list (limit=101), regular card view preferred.
 */
import {chromium} from '@playwright/test'
import {fileURLToPath} from 'node:url'
import {resolve} from 'node:path'
import {
  formatSnapshotTable,
  sampleDesktopMemoryRss,
} from './bench-desktop-memory.mjs'

const args = process.argv.slice(2)
const opt = (name, fallback) => {
  const index = args.indexOf(`--${name}`)
  return index >= 0 ? args[index + 1] : fallback
}
const has = (name) => args.includes(`--${name}`)

/** Absolute progress through the filtered list (window may stay capped while start advances). */
export function scrollProgress(windowStart, loaded) {
  return Math.max(0, Number(windowStart) || 0) + Math.max(0, Number(loaded) || 0)
}

export function scrollStopReason(loaded, total, target, windowStart = 0) {
  const progress = scrollProgress(windowStart, loaded)
  if (progress >= target) return 'target'
  if (total > 0 && progress >= total) return 'exhausted'
  return null
}

function usage() {
  console.log(`Usage:
  node scripts/bench-desktop-scroll-memory.mjs --count N [--cdp PORT] [--media-type ID]
                                              [--settle-ms MS] [--label NAME] [--json]

Start Electron with CDP first:
  MEDIA_CHIPS_CDP_PORT=9222 npm run electron`)
}

async function sleep(ms) {
  await new Promise((resolve) => setTimeout(resolve, ms))
}

async function readListState(page) {
  return page.evaluate(async () => {
    const {useItemsStore} = await import('/src/stores/items.ts')
    const store = useItemsStore()
    const grid = document.querySelector('.items-page-grid[data-infinite-window-start], .items-page-grid[data-window-start]')
    const windowStart = Number(
      grid?.getAttribute('data-infinite-window-start')
      || grid?.getAttribute('data-window-start')
      || 0,
    ) || 0
    return {
      loaded: store.itemsOnPage.length,
      windowStart,
      total: Number(store.totalFiltered) || 0,
      limit: Number(store.limit) || 0,
      view: Number(store.view) || 0,
      path: location.pathname + location.search,
    }
  })
}

async function findAppPage(browser) {
  const pages = browser.contexts().flatMap((context) => context.pages())
  const ranked = []
  for (const page of pages) {
    let url = ''
    try {
      url = page.url()
    } catch {
      continue
    }
    if (!url || url === 'about:blank') continue
    if (/devtools:\/\//i.test(url)) continue
    ranked.push({page, url, score: /localhost:\d+|127\.0\.0\.1:\d+/i.test(url) ? 2 : 1})
  }
  ranked.sort((a, b) => b.score - a.score)
  return ranked[0]?.page || null
}

async function main() {
  if (has('help') || has('h')) {
    usage()
    process.exit(0)
  }
  if (process.platform !== 'darwin') {
    console.error('Desktop RSS sampling is implemented for macOS (darwin) only.')
    process.exit(1)
  }

  const target = Math.max(1, Number(opt('count', '600')) || 600)
  const cdpPort = Number(opt('cdp', process.env.MEDIA_CHIPS_CDP_PORT || '9222')) || 9222
  const mediaTypeId = Number(opt('media-type', '1')) || 1
  const settleMs = Math.max(0, Number(opt('settle-ms', '2500')) || 2500)
  const labelPrefix = opt('label', '') || `scroll-${target}`
  const asJson = has('json')
  const cdpUrl = `http://127.0.0.1:${cdpPort}`

  let browser
  try {
    browser = await chromium.connectOverCDP(cdpUrl)
  } catch (error) {
    console.error(`Cannot connect to Electron CDP at ${cdpUrl}`)
    console.error('Start with: MEDIA_CHIPS_CDP_PORT=9222 npm run electron')
    console.error(String(error?.message || error))
    process.exit(1)
  }

  try {
    const page = await findAppPage(browser)
    if (!page) throw new Error('No Electron renderer page found over CDP')

    // Close extra windows (e.g. player) so RSS compares one renderer.
    for (const extra of browser.contexts().flatMap((context) => context.pages())) {
      if (extra === page) continue
      let url = ''
      try {
        url = extra.url()
      } catch {
        continue
      }
      if (!url || url === 'about:blank' || /devtools:\/\//i.test(url)) continue
      try {
        await extra.close()
      } catch {
        // ignore
      }
    }

    const currentUrl = page.url()
    let origin = 'http://127.0.0.1:3000'
    try {
      origin = new URL(currentUrl).origin
    } catch {
      // Fall back to the Vite dev default when the first page has no usable URL yet.
    }
    const mediaUrl = `${origin}/media?mediaTypeId=${mediaTypeId}`
    if (!/\/media(?:\?|$)/.test(currentUrl)) {
      await page.goto(mediaUrl, {waitUntil: 'domcontentloaded'})
    }
    await page.waitForSelector('.items-page-grid .item, .retained-item', {timeout: 60000})
    await sleep(800)

    let state = await readListState(page)
    if (state.limit !== 101) {
      throw new Error(`Infinite scroll required (store.limit=101), got limit=${state.limit}. Enable infinite scroll in page settings, then retry.`)
    }

    const before = sampleDesktopMemoryRss({label: `${labelPrefix}-before`})
    if (!asJson) {
      console.log(`list before scroll: loaded=${state.loaded} windowStart=${state.windowStart} total=${state.total} view=${state.view} ${state.path}`)
      console.log(formatSnapshotTable(before))
      console.log('')
    }

    let previousProgress = scrollProgress(state.windowStart, state.loaded)
    let stalled = 0
    for (let step = 0; step < 400; step++) {
      state = await readListState(page)
      const stop = scrollStopReason(state.loaded, state.total, target, state.windowStart)
      if (stop) break
      await page.locator('.main-scroll').evaluate((el) => {
        // Nudge off the end so the sentinel can re-fire after a capped window trim.
        if (el.scrollTop + el.clientHeight >= el.scrollHeight - 2) {
          el.scrollTop = Math.max(0, el.scrollTop - 80)
        }
        el.scrollTop = el.scrollHeight
      })
      await sleep(350)
      const next = await readListState(page)
      const progress = scrollProgress(next.windowStart, next.loaded)
      stalled = progress === previousProgress ? stalled + 1 : 0
      previousProgress = progress
      if (stalled > 16) {
        throw new Error(`Infinite scroll stalled at progress=${progress} loaded=${next.loaded} windowStart=${next.windowStart} (wanted ${target})`)
      }
      if (!asJson && step % 5 === 0) {
        console.log(`scrolling… progress=${progress}/${Math.min(target, next.total || target)} (loaded=${next.loaded} windowStart=${next.windowStart})`)
      }
    }

    state = await readListState(page)
    const stop = scrollStopReason(state.loaded, state.total, target, state.windowStart)
    if (!stop) {
      throw new Error(`Did not reach target: progress=${scrollProgress(state.windowStart, state.loaded)} loaded=${state.loaded} windowStart=${state.windowStart} total=${state.total} wanted=${target}`)
    }

    await page.locator('.main-scroll').evaluate((el) => {
      el.scrollTop = 0
    })
    await sleep(settleMs)

    const after = sampleDesktopMemoryRss({label: `${labelPrefix}-after`})
    const finalState = await readListState(page)
    const summary = {
      target,
      loaded: finalState.loaded,
      windowStart: finalState.windowStart,
      progress: scrollProgress(finalState.windowStart, finalState.loaded),
      total: finalState.total,
      view: finalState.view,
      stop,
      beforeDesktopRssMb: before.desktopRssMb,
      afterDesktopRssMb: after.desktopRssMb,
      deltaDesktopRssMb: Math.round((after.desktopRssMb - before.desktopRssMb) * 10) / 10,
      beforeRendererRssMb: before.byRole.renderer?.rssMb || 0,
      afterRendererRssMb: after.byRole.renderer?.rssMb || 0,
      rendererCountAfter: after.byRole.renderer?.count || 0,
    }

    if (asJson) {
      console.log(JSON.stringify({summary, before, after}, null, 2))
    } else {
      console.log(`\nlist after scroll+top: progress=${summary.progress} loaded=${finalState.loaded} windowStart=${finalState.windowStart} total=${finalState.total} stop=${stop}`)
      console.log(formatSnapshotTable(after))
      console.log(`\nsummary: progress=${summary.progress} target=${summary.target} loaded=${summary.loaded} windowStart=${summary.windowStart} desktop ${summary.beforeDesktopRssMb} → ${summary.afterDesktopRssMb} MB (Δ ${summary.deltaDesktopRssMb}) renderer ${summary.beforeRendererRssMb} → ${summary.afterRendererRssMb} MB ×${summary.rendererCountAfter}`)
    }
    // CDP keeps the event loop alive; exit without Browser.close() (that would quit Electron).
    process.exit(0)
  } finally {
    browser = null
  }
}

const isDirectRun = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)
if (isDirectRun) {
  main().catch((error) => {
    console.error(error?.stack || error)
    process.exit(1)
  })
}
