import {test, expect} from '@playwright/test'
import {disableFeatureHints, forceAppLocale, dismissOnboardingIfVisible, waitForAppShell} from './helpers'

test('opens backups for a database and switches the list without activating it', async ({page, request}) => {
  test.setTimeout(90_000)
  const config = await (await request.get('/api/config')).json()
  const active = config.databases.find((entry: {active: boolean}) => entry.active)
  const other = {id: 'backups-e2e-other', name: 'Backup test library', active: false, createdAt: Date.now()}
  expect((await request.post('/api/update-config', {data: {databases: [...config.databases, other]}})).ok()).toBeTruthy()
  try {
    await disableFeatureHints(page, {locale: 'en'})
    await forceAppLocale(page, 'en')
    await page.route('**/api/TasksBackups/getBackups?*', route => {
      const id = new URL(route.request().url()).searchParams.get('databaseId')
      return route.fulfill({json: [{date: id === other.id ? 'other-backup' : 'active-backup', size: '1.00'}]})
    })
    await page.goto('/settings?tab=database')
    await waitForAppShell(page)
    await dismissOnboardingIfVisible(page)
    // Backups open from the shared toolbar control; the dialog then switches libraries
    // without activating them (per-card backup icons exist only on the active DB).
    await page.locator('.databases__toolbar').getByRole('button', {name: /^(Manage backups|Управление резервными копиями)$/}).click()
    const dialog = page.locator('.backups-dialog')
    await expect(dialog).toBeVisible()
    await dialog.getByRole('combobox').first().click()
    // Custom v-select item slots clear the native title; match the visible library name.
    await page.getByRole('listbox').getByText(other.name, {exact: true}).click()
    await expect(dialog).toContainText(other.name)
    await expect(dialog.locator('.backups-card')).toContainText('other-backup')
    await dialog.locator('.backups-card').click()
    await dialog.getByRole('combobox').first().click()
    await page.getByRole('listbox').getByText(active.name, {exact: true}).click()
    await expect(dialog.locator('.backups-card')).toContainText('active-backup')
    await expect(dialog.locator('.backups-card--selected')).toHaveCount(0)
    expect((await (await request.get('/api/config')).json()).databases.find((entry: {active: boolean}) => entry.active).id).toBe(active.id)
  } finally {
    await request.post('/api/update-config', {data: {databases: config.databases}}).catch(() => undefined)
  }
})
