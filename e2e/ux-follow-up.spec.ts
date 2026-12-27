import {expect, test, type Page} from '@playwright/test'
import {CONTEXT_MENU_ACTIVATION_DELAY_MS} from '../src/components/app/contextMenuActivation'
import {disableFeatureHints} from './helpers'

// Run only against a disposable UX fixture. Each viewport uses its own copy.
// Video IDs 1..24 in order, ratings 5/4/3/2, favorite + unwatched IDs 4/8/12/16.
test.skip(process.env.MEDIA_CHIPS_UX_FIXTURE !== '1', 'Requires the populated UX audit profile')

const cards = '.items-page-grid .item[data-item-id]'
const ids = (page: Page) => page.locator(cards).evaluateAll(rows =>
  rows.map(row => Number(row.getAttribute('data-item-id'))).sort((a, b) => a - b))

test.beforeEach(async ({page}) => {
  await disableFeatureHints(page, {locale: 'ru'})
  await page.goto('/media?mediaTypeId=1')
  await expect(page.locator(cards).first()).toBeVisible()
})

test('an empty replacement never submits a bulk edit', async ({page, request}) => {
  const scores = () => Promise.all([1, 2, 3, 4].map(async id => {
    const response = await request.get('/api/Media/' + id)
    return (await response.json()).rating
  }))
  expect(await scores()).toEqual([5, 4, 3, 2])
  const writes: string[] = []
  page.on('request', req => {
    if (req.url().endsWith('/api/bulk-meta/apply')) writes.push(req.url())
  })
  await page.locator('.mdi-checkbox-marked-outline:visible').first().click()
  for (const id of [1, 2]) await page.locator(`${cards}[data-item-id="${id}"] .item-select-btn`).click()
  await page.locator('.items-selection .mdi-pencil-plus').click()
  const rating = page.locator('.bulk-editing [data-bulk-field="rating"]')
  await rating.getByText('Заменить', {exact: true}).click()
  await expect(rating).toContainText('Выберите оценку')
  await expect(page.locator('.edit-dialog-card button:has(.mdi-content-save)')).toBeDisabled()
  await page.keyboard.press('Control+Enter')
  await page.reload()
  await expect(page.locator(cards).first()).toBeVisible()
  expect(writes).toEqual([])
  expect(await scores()).toEqual([5, 4, 3, 2])
})

test('a quick-only view restores the same four videos after reload', async ({page}) => {
  const filters = page.locator('.mdi-filter-outline:visible').first()
  const expected = [4, 8, 12, 16]
  const name = 'UX ' + Date.now()
  await filters.click()
  await page.getByText('Избранное', {exact: true}).first().click()
  await page.getByText('Не смотрел', {exact: true}).first().click()
  await expect.poll(() => ids(page)).toEqual(expected)
  await page.locator('.filters-top__chrome-more').click()
  const manage = page.getByText('Управление сохранёнными видами…')
  await expect(manage).toBeVisible()
  // The menu deliberately ignores presses during the double-click guard.
  await page.waitForTimeout(CONTEXT_MENU_ACTIVATION_DELAY_MS)
  await manage.click()
  await page.locator('.saved-filter-create__field input').fill(name)
  const saved = page.waitForResponse(r => r.url().endsWith('/api/SavedFilter') && r.request().method() === 'POST')
  await page.locator('.saved-filter-create__btn').click()
  expect((await saved).ok()).toBe(true)
  await page.reload()
  await expect.poll(async () => (await ids(page)).length).toBeGreaterThan(4)
  await filters.click()
  await page.getByText(name, {exact: true}).first().click()
  await expect.poll(() => ids(page)).toEqual(expected)
})
