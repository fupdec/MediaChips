import fs from 'node:fs'
import path from 'node:path'
import {expect, test} from '@playwright/test'
import {bulkImportRoots, getImageMediaType, listMediaItems, waitForAppShell, writeTinyJpegDir} from './helpers'

test('bare media URL resolves to a visible media type', async ({page, request}) => {
  const types = await (await request.get('/api/MediaType')).json()
  const first = types.find((type: {hidden: boolean}) => !type.hidden)
  await page.goto('/media')
  await expect(page).toHaveURL(new RegExp('mediaTypeId=' + first.id + '(?:&|$)'))
  await expect(page.locator('.items-page-header__name').first()).toBeVisible()
})

test('local-only home does not advertise a loopback share link', async ({page}) => {
  await page.route('**/api/config', async route => {
    const response = await route.fetch()
    await route.fulfill({response, json: {...await response.json(), allowLanAccess: false}})
  })
  await page.goto('/')
  await waitForAppShell(page)
  await expect(page.locator('.home-welcome, .home-choose-folder')).toBeVisible()
  await expect(page.locator('.v-alert button').filter({hasText: /127\.0\.0\.1|localhost/})).toHaveCount(0)
})

test('mobile settings keep selected controls in view', async ({page}) => {
  await page.setViewportSize({width: 390, height: 844})
  await page.goto('/settings')
  const toggle = page.locator('[aria-controls="settings-sections"]')
  await toggle.click()
  await page.locator('#settings-doc-tab-maintenance').click()
  await expect(page).toHaveURL(/tab=maintenance/)
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')
  await expect(page.locator('.settings-page-layout__content')).toBeInViewport()
})

test('lite images open directly in galleries and their catalog parents remain browsable', async ({page, request}) => {
  const {dir, cleanup} = writeTinyJpegDir(0)
  try {
    const folder = path.join(dir, 'GallerySource')
    fs.mkdirSync(folder)
    const type = await getImageMediaType(request)
    const files = ['cover.jpg', 'second.jpg'].map(name => path.join(folder, name))
    for (const [index, file] of files.entries()) {
      await page.setContent('<body style="background:' + (index ? 'navy' : 'teal') + '"></body>')
      await page.screenshot({path: file, type: 'jpeg'})
    }
    await bulkImportRoots(request, {type, roots: [folder]})
    const data = await listMediaItems(request, {mediaTypeId: type.id})
    const rows = (data.results ?? data.items ?? []) as {id: number; path: string}[]
    const mediaIds = rows.filter(row => files.includes(row.path)).map(row => row.id)
    expect(mediaIds).toHaveLength(2)
    const response = await request.post('/api/Gallery', {data: {title: 'Direct gallery', mediaIds}})
    const {gallery} = await response.json()
    await page.goto('/galleries')
    const cover = page.locator('[data-gallery-id="' + gallery.id + '"] img').first()
    await expect.poll(() => cover.evaluate(img => (img as HTMLImageElement).naturalWidth)).toBeGreaterThan(0)
    await page.locator('[data-gallery-id="' + gallery.id + '"] .main-img').click()
    await expect.poll(() => page.locator('.dialog-gallery__thumb img').evaluateAll(images =>
      images.filter(img => (img as HTMLImageElement).naturalWidth > 0).length,
    )).toBe(2)

    await page.route('**/api/browse/listDirectory', route =>
      route.fulfill({status: 403, json: {message: 'Path is outside configured media roots'}}))
    await page.goto('/folders?path=' + encodeURIComponent(dir))
    await expect(page.getByText('GallerySource', {exact: true}).first()).toBeVisible()
    await expect(page.locator('.v-alert.text-error')).toHaveCount(0)
    await expect(page.locator('.folders-page__actions .mdi-folder-plus-outline')).toHaveCount(0)
    await expect(page.getByText('Path is outside configured media roots')).toHaveCount(0)
  } finally {
    cleanup()
  }
})

test('phone library puts secondary actions and extra destinations in menus', async ({page}) => {
  await page.setViewportSize({width: 390, height: 800})
  await page.goto('/media')
  await waitForAppShell(page)
  await expect(page.locator('.bottom-menu__button:visible')).toHaveCount(5)
  await page.locator('.app-bar-overflow__more').click()
  await expect(page.locator('.app-bar-more-menu .mdi-dice-5')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.locator('.bottom-menu__button.btn-hidden').click()
  await expect(page.locator('.bottom-more-menu')).toBeVisible()
})

test('empty Home offers import before widget setup', async ({page}) => {
  await page.route('**/api/home/extended-stats', async route => {
    const response = await route.fetch()
    await route.fulfill({response, json: {...await response.json(), total: 0}})
  })
  await page.goto('/')
  await waitForAppShell(page)
  await expect(page.locator('.home-choose-folder__cta')).toBeVisible()
  await expect(page.locator('.home-welcome, .home-customize-hint, [data-feature-hint="customize-home-widgets"]')).toHaveCount(0)
  await page.locator('.home-choose-folder button').filter({has: page.locator('.mdi-server-network-outline')}).click()
  await expect(page.locator('.media-adding-dialog__tabs [aria-selected="true"] .mdi-server-network-outline')).toBeVisible()
})
