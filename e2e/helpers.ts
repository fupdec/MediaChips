import fs from 'fs'
import os from 'os'
import path from 'path'
import {expect, type APIRequestContext, type Page} from '@playwright/test'
import {FEATURE_HINTS} from '../src/services/featureHints'

/**
 * Feature hints are marked seen in global-setup. When a locale is supplied, override
 * /api/config per page: locale lives in global app config now, so Setting mocks alone
 * no longer switch the UI language. Fetch the upstream body with Node `fetch` so the
 * request does not re-enter Playwright routes (page.request / route.fetch can settle
 * the interception and throw "Route is already handled" in Playwright 1.61).
 */
export async function disableFeatureHints(page: Page, options: {locale?: string} = {}) {
  if (!options.locale) return
  await page.addInitScript(code => {
    try { sessionStorage.setItem('mediachips.locale', code) } catch { /* ignore */ }
  }, options.locale)
  const locale = options.locale
  const seenFeatureHints = FEATURE_HINTS.map(hint => hint.id).join(',')
  await page.route(/\/(?:config\.json|api\/config)(?:\?|$)/, async route => {
    if (route.request().method() !== 'GET') {
      await route.fallback()
      return
    }
    try {
      const upstream = await fetch(route.request().url())
      const config = await upstream.json() as Record<string, unknown>
      await route.fulfill({
        status: upstream.status,
        contentType: 'application/json',
        body: JSON.stringify({...config, seenFeatureHints, locale}),
      })
    } catch {
      await route.fallback()
    }
  })
}

/** Force settings hydrate onto one locale. Pair with disableFeatureHints({locale}). */
export async function forceAppLocale(page: Page, locale: string) {
  await page.addInitScript(code => {
    try { sessionStorage.setItem('mediachips.locale', code) } catch { /* ignore */ }
  }, locale)
  await page.route('**/api/Setting', async route => {
    // Only the collection endpoint — `/api/Setting/foo` must reach the real server.
    if (new URL(route.request().url()).pathname !== '/api/Setting') {
      await route.fallback()
      return
    }
    if (route.request().method() !== 'GET') {
      await route.fallback()
      return
    }
    try {
      const upstream = await fetch(route.request().url())
      const rows = await upstream.json() as Array<{option: string; value: string}>
      await route.fulfill({
        status: upstream.status,
        contentType: 'application/json',
        body: JSON.stringify([
          ...rows.filter(row => row.option !== 'locale'),
          {option: 'locale', value: locale},
        ]),
      })
    } catch {
      await route.fallback()
    }
  })
}

/**
 * Every page is its own client of the one shared E2E server, so a heavy-task lease taken by a test in
 * another worker (or left by a closed page for up to three minutes) would disable this page's start
 * buttons. Give the page private leases and hide other clients' running tasks; the lock rules
 * themselves are covered by unit tests (heavyTaskLeases, BackgroundTasks.routes).
 */
export async function isolateHeavyTaskLocks(page: Page) {
  await page.route(/\/api\/background-tasks\/heavy-leases(?:\/|\?|$)/, route => {
    const request = route.request()
    if (request.method() === 'POST' && !request.url().includes('/renew')) {
      return route.fulfill({status: 201, json: {token: `e2e-${Math.random().toString(36).slice(2)}`, ttlMs: 180_000}})
    }
    return route.fulfill({status: 204})
  })
  await page.route(/\/api\/background-tasks(?:\?|$)/, async route => {
    try {
      const upstream = await fetch(route.request().url(), {
        method: route.request().method(),
        headers: route.request().headers(),
      })
      const body = await upstream.json() as Record<string, unknown>
      await route.fulfill({
        status: upstream.status,
        contentType: 'application/json',
        body: JSON.stringify({...body, heavy: []}),
      })
    } catch {
      await route.fallback()
    }
  })
}

/**
 * AppBar can paint before Dialogs registers showAddMediaDialog; a single click is then a no-op.
 * Retry until the picker is mounted and visible.
 */
export async function openMediaAddingDialog(page: Page) {
  const dialog = page.locator('.media-adding-dialog')
  const addButton = page.getByRole('button', {name: /^(Add media|Добавить медиа)$/}).first()
  await expect(addButton).toBeVisible({timeout: 30_000})
  await expect(async () => {
    if (!await dialog.isVisible().catch(() => false)) {
      await addButton.click({trial: false})
    }
    await expect(dialog).toBeVisible({timeout: 2_000})
  }).toPass({timeout: 30_000})
  return dialog
}

const TINY_JPEG =Buffer.from([0xff, 0xd8, 0xff, 0xd9])

export async function waitForBlockingOverlaysToClose(page: Page) {
  await expect(page.locator('.v-overlay--active')).toHaveCount(0, {timeout: 15_000})
}

export async function dismissOnboardingIfVisible(page: Page) {
  const skipButton = page.getByRole('button', {name: /^(skip|omitir|пропустить|跳过)$/i})
  const deadline = Date.now() + 20_000

  while (Date.now() < deadline) {
    if (await skipButton.isVisible().catch(() => false)) {
      await skipButton.click()
      await expect(skipButton).toBeHidden({timeout: 15_000})
      await waitForBlockingOverlaysToClose(page)
      return
    }

    const activeOverlays = await page.locator('.v-overlay--active').count()
    if (activeOverlays === 0) {
      await page.waitForTimeout(500)
      if (
        !(await skipButton.isVisible().catch(() => false))
        && await page.locator('.v-overlay--active').count() === 0
      ) {
        return
      }
      continue
    }

    await page.waitForTimeout(250)
  }

  await waitForBlockingOverlaysToClose(page)
}

export async function waitForAppShell(page: Page) {
  await expect(page.locator('#app')).toBeVisible({timeout: 30_000})
  await expect(page.locator('.v-application')).toBeVisible({timeout: 30_000})
}

export async function openSettingsTab(page: Page, tabId: string) {
  await page.goto('/settings')
  await waitForAppShell(page)
  await dismissOnboardingIfVisible(page)
  const tab = page.locator(`#${tabId}`)
  await expect(tab).toBeAttached()
  // Narrow screens keep the section list collapsed behind a button.
  const toggle = page.locator('[aria-controls="settings-sections"]')
  if (await toggle.isVisible()) await toggle.click()
  await tab.click()
}

export type MediaTypeRow = {
  id: number
  type?: string | null
  name?: string | null
  extensions?: string | null
}

export async function getImageMediaType(request: APIRequestContext): Promise<MediaTypeRow> {
  const response = await request.get('/api/MediaType')
  expect(response.ok()).toBeTruthy()
  const types = await response.json() as MediaTypeRow[]
  const image = types.find((row) => String(row.type || '').toLowerCase() === 'image')
  expect(image?.id).toBeTruthy()
  return image!
}

export function writeTinyJpegDir(count: number, prefix = 'mc-e2e-import-'): {dir: string; cleanup: () => void} {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix))
  const token = path.basename(dir)
  for (let i = 0; i < count; i += 1) {
    // Unique trailing bytes keep shared-library imports from treating these as copies.
    fs.writeFileSync(
      path.join(dir, `smoke-${String(i).padStart(3, '0')}.jpg`),
      Buffer.concat([TINY_JPEG, Buffer.from(`${token}-${i}`)]),
    )
  }
  return {
    dir,
    cleanup: () => fs.rmSync(dir, {recursive: true, force: true}),
  }
}

export async function bulkImportRoots(
  request: APIRequestContext,
  options: {type: number | MediaTypeRow; roots: string[]},
) {
  const type = typeof options.type === 'number'
    ? options.type
    : {id: options.type.id, type: options.type.type, extensions: options.type.extensions}
  const response = await request.post('/api/Task/addMediaBulk', {
    data: {
      mode: 'lite',
      type,
      roots: options.roots,
    },
    timeout: 120_000,
  })
  expect(response.ok()).toBeTruthy()
  return response.json() as Promise<{
    scanned: number
    inserted: number
    skipped: number
    errors: string[]
  }>
}

export async function listMediaItems(
  request: APIRequestContext,
  body: {mediaTypeId: number; page?: number; limit?: number; skipTotals?: boolean},
) {
  const response = await request.post('/api/Media/items', {
    data: {
      mediaTypeId: body.mediaTypeId,
      page: body.page ?? 1,
      limit: body.limit ?? 60,
      skipTotals: body.skipTotals ?? true,
      sortBy: 'id',
      direction: 'desc',
    },
  })
  expect(response.ok()).toBeTruthy()
  return response.json() as Promise<{
    results?: unknown[]
    items?: unknown[]
    total?: number
    [key: string]: unknown
  }>
}

export async function createWatchedFolder(
  request: APIRequestContext,
  options: {path: string; types: number[]; name?: string},
) {
  const response = await request.post('/api/WatchedFolder', {
    data: {
      folder: {
        path: options.path,
        name: options.name ?? 'e2e-watched',
        watch: true,
      },
      types: options.types,
    },
  })
  expect(response.status()).toBe(201)
}

export async function assessWatchedFolder(request: APIRequestContext, folderPath: string) {
  const response = await request.post('/api/WatchedFolder/assess', {
    data: {path: folderPath},
  })
  expect(response.ok()).toBeTruthy()
  return response.json() as Promise<{
    path: string
    fileCount: number
    grade?: string
    [key: string]: unknown
  }>
}

/** Fails with the elements that stick out past the container's right edge, so a layout overflow names its cause. */
export async function expectNoHorizontalOverflow(locator: ReturnType<Page['locator']>) {
  // Re-check until layout settles: right after a viewport change the shell (v-main padding, drawers) is still animating.
  await expect(async () => {
    await checkHorizontalOverflow(locator)
  }).toPass({timeout: 5_000})
}

async function checkHorizontalOverflow(locator: ReturnType<Page['locator']>) {
  const report = await locator.evaluate(root => {
    const box = root.getBoundingClientRect()
    const describe = (el: Element) => {
      const parts: string[] = []
      for (let node: Element | null = el; node && node !== root && parts.length < 4; node = node.parentElement) {
        const cls = [...node.classList].filter(name => !name.startsWith('v-theme')).slice(0, 2).join('.')
        parts.unshift(node.tagName.toLowerCase() + (cls ? '.' + cls : ''))
      }
      return parts.join(' > ')
    }
    const offenders = [...root.querySelectorAll('*')]
      .map(el => ({el, right: el.getBoundingClientRect().right, width: el.getBoundingClientRect().width}))
      .filter(item => item.width > 0 && item.right > box.right + 1)
      // Keep the outermost offenders: a child of an overflowing element is usually not the cause.
      .filter((item, _, all) => !all.some(other => other.el !== item.el && other.el.contains(item.el)))
      .slice(0, 8)
      .map(item => `${describe(item.el)} (+${Math.round(item.right - box.right)}px, width ${Math.round(item.width)})`)
    return {width: root.clientWidth, scrollWidth: root.scrollWidth, offenders}
  })
  expect(report.scrollWidth, `Horizontal overflow:\n${report.offenders.join('\n')}`).toBeLessThanOrEqual(report.width)
}
