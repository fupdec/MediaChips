import {test, expect} from '@playwright/test'
import {disableFeatureHints, dismissOnboardingIfVisible, waitForAppShell} from './helpers'
import type {CopyDiscoveryJob} from '../shared/copyDiscovery'

test('starts a persistent background scan, restores its results and undoes a link', async ({page}) => {
  await disableFeatureHints(page)
  const requests: unknown[] = []
  let job: CopyDiscoveryJob | undefined
  const id = '11111111-1111-4111-8111-111111111111'
  const itemId = '22222222-2222-4222-8222-222222222222'
  await page.route('**/api/copy-discovery/jobs**', route => {
    const request = route.request(), url = new URL(request.url())
    if (request.method() === 'POST' && url.pathname.endsWith('/jobs')) {
      requests.push(request.postDataJSON())
      job = {id, state: 'verifying', method: 'oshash', roots: [{key: '/Volumes/Archive'}], mediaId: null,
        createdAt: '2026-10-18', updatedAt: '2026-10-18', error: null, total: 1,
        counts: {checking: 1}, truncated: false,
        items: [{id: itemId, path: '/Volumes/Archive/renamed.mp4', name: 'renamed.mp4', size: 500000, version: 'v1',
          state: 'checking', candidateIds: [42], mediaId: null, copyId: null, error: null}]}
      return route.fulfill({status: 202, json: job})
    }
    if (request.method() === 'POST' && url.pathname.endsWith('/undo')) {
      job!.counts = {dismissed: 1}; job!.items[0].state = 'dismissed'
      return route.fulfill({json: job})
    }
    return route.fulfill({json: job ? [job] : []})
  })
  await page.goto('/settings?tab=database&section=copy_discovery')
  await waitForAppShell(page); await dismissOnboardingIfVisible(page)
  const panel = page.getByTestId('copy-discovery')
  await panel.getByRole('textbox', {name: /Folders or files to check|Папки или файлы для проверки/}).fill('/Volumes/Archive')
  await panel.getByRole('button', {name: /^(Find copies|Найти копии)$/}).click()
  await expect.poll(() => requests).toEqual([{roots: [{key: '/Volumes/Archive'}]}])
  await expect(panel.getByRole('button', {name: /^(Stop|Остановить)$/})).toBeVisible()
  job!.state = 'completed'; job!.counts = {attached: 1}
  Object.assign(job!.items[0], {state: 'attached', mediaId: 42, copyId: 'saved-copy'})
  await page.reload()
  await waitForAppShell(page)
  const summary = panel.getByTestId('copy-discovery-summary')
  await expect(summary.locator('.copy-discovery__stat').filter({hasText: /^\s*1\s*(Attached|Привязано)/i})).toBeVisible()
  await panel.locator('.copy-discovery__history-toggle').click()
  const history = panel.getByRole('region', {name: /(Check history|История проверок) \(1\)/})
  await expect(history.getByText('/Volumes/Archive', {exact: true})).toBeVisible()
  await expect(history).toContainText(/1 attached|1 привязано/)
  await history.locator('summary').click()
  const result = panel.locator('.copy-discovery__result .copy-discovery__path')
  await expect(result.getByText('renamed.mp4', {exact: true})).toBeVisible()
  await result.hover()
  await expect(page.getByRole('tooltip').filter({hasText: '/Volumes/Archive/renamed.mp4'})).toBeVisible()
  const undo = panel.getByRole('button', {name: /Unlink and ignore this match|Отвязать и больше не предлагать/})
  await undo.click()
  await expect(undo).toHaveCount(0)
  expect(job!.counts.dismissed).toBe(1)
  await page.screenshot({path: '/tmp/mc-copy-discovery-panel.png', fullPage: true})
})

test('offers per-file choices for ambiguous results in settings', async ({page}) => {
  await disableFeatureHints(page)
  const job: CopyDiscoveryJob = {id: '11111111-1111-4111-8111-111111111111', state: 'completed', method: 'oshash',
    roots: [{key: '/Volumes/Archive'}], mediaId: null, createdAt: '2026-10-18', updatedAt: '2026-10-18', error: null,
    counts: {ambiguous: 1}, total: 1, truncated: false,
    items: [{id: '22222222-2222-4222-8222-222222222222', path: '/Volumes/Archive/movie.mp4', name: 'movie.mp4',
      size: 500000, version: 'v1', state: 'ambiguous', candidateIds: [41, 42], mediaId: null, copyId: null, error: null,
      candidates: [{id: 41, name: 'Original movie', path: '/Movies/original.mp4'}, {id: 42, name: 'Archive movie', path: '/Archive/movie.mp4'}]}]}
  await page.route('**/api/copy-discovery/jobs**', route => route.fulfill({json: [job]}))
  await page.goto('/settings?tab=database&section=copy_discovery')
  await waitForAppShell(page); await dismissOnboardingIfVisible(page)
  const panel = page.getByTestId('copy-discovery')
  const summary = panel.getByTestId('copy-discovery-summary')
  await expect(summary.locator('.copy-discovery__stat').filter({hasText: /^\s*1\s*(Need review|Требуют выбора)/i})).toBeVisible()
  await panel.locator('.copy-discovery__history-toggle').click()
  await expect(panel.getByRole('region', {name: /(Check history|История проверок) \(1\)/})).toContainText(/1 need review|1 требуют выбора/)
  await panel.getByRole('region').locator('summary').click()
  await panel.getByTestId('copy-discovery-candidates').click()
  await expect(page.getByRole('button', {name: /Link to Archive movie|Привязать к «Archive movie»/})).toBeVisible()
})

test('switches path editing modes and opens the legacy source mapping link', async ({page}) => {
  await disableFeatureHints(page)
  await page.goto('/settings?tab=files&section=bulk_paths')
  await waitForAppShell(page)
  await dismissOnboardingIfVisible(page)
  const paths = page.locator('#settings-bulk-paths')
  const root = /Change root folder in bulk|Пакетная смена корневой папки/
  await expect(paths.getByRole('button', {name: root})).toHaveCount(0)
  await expect(paths.getByRole('button', {name: /Find and replace in paths|Найти и заменить в путях/})).toHaveCount(0)
  await paths.getByRole('button', {name: /Edit paths|Изменить пути/}).click()
  const editor = page.getByRole('dialog')
  await expect(editor.locator('.relink-dialog__paths')).toBeVisible()
  await expect.poll(async () => editor.evaluate(dialog => {
    const left = (selector: string) => dialog.querySelector(selector)!.getBoundingClientRect().left
    return Math.abs(left('.v-tabs') - left('.relink-dialog__body > .v-alert'))
  })).toBeLessThan(1)
  await editor.getByRole('tab', {name: /Find and replace in paths|Найти и заменить в путях/}).click()
  await expect(editor.locator('.bulk-paths__toolbar')).toBeVisible()
  await editor.getByRole('tab', {name: root}).click()
  await expect(editor.locator('.relink-dialog__paths')).toBeVisible()
  await page.goto('/settings?tab=maintenance&section=source_mapping')
  await waitForAppShell(page)
  const mapping = page.locator('.files-copies__mapping')
  await expect(mapping.getByTestId('source-root-mapping')).toBeVisible()
  const sample = mapping.getByTestId('source-mapping-sample')
  await sample.locator('.text-body-1').click()
  await expect(sample.locator('input')).toBeChecked()
  await sample.locator('.text-body-1').click()
  await expect(sample.locator('input')).not.toBeChecked()
})
