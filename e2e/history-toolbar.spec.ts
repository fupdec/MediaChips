import {test, expect} from '@playwright/test'
import {disableFeatureHints, dismissOnboardingIfVisible, waitForAppShell} from './helpers'

test('history toolbar shortcut is optional, persists and inherits the toolbar color', async ({page, request}) => {
  // The shortcut lives in the classic app bar; the compact header (the default) puts history in its more menu.
  const setSetting = async (option: string, value: string) =>
    expect((await request.put(`/api/Setting/${option}`, {data: {value}})).ok()).toBeTruthy()
  // A fresh database has no row yet (empty body): the default is the compact header.
  const storedChrome = await (await request.get('/api/Setting/sidebarChrome')).text()
  const priorChrome = (storedChrome ? JSON.parse(storedChrome)?.value : null) ?? '1'
  await setSetting('sidebarChrome', '0')
  await setSetting('showHistoryInAppBar', '0')
  try {
  await disableFeatureHints(page)
  await page.goto('/settings?tab=appearance&section=appearance_navigation')
  await waitForAppShell(page)
  await dismissOnboardingIfVisible(page)
  const toggle=page.getByTestId('settings-history-button').locator('input[type=checkbox]')
  const shortcut=page.locator('.history-toolbar-trigger')
  await expect(toggle).not.toBeChecked()
  await expect(shortcut).toHaveCount(0)
  const saved=page.waitForResponse(response=>response.url().includes('/api/Setting/showHistoryInAppBar')&&response.request().method()==='PUT'&&response.ok())
  await toggle.press('Space')
  await saved
  await expect(shortcut).toBeVisible()
  await expect(shortcut).not.toHaveClass(/text-primary|v-btn--variant-tonal/)
  const iconColor=await shortcut.evaluate(el=>getComputedStyle(el).color)
  const helpColor=await page.locator('.v-app-bar .mdi-help-circle-outline').evaluate(el=>getComputedStyle(el.closest('button')!).color)
  expect(iconColor).toBe(helpColor)
  await page.reload()
  await expect(page.getByTestId('settings-history-button')).toBeVisible({timeout:30_000})
  await expect(toggle).toBeChecked()
  await expect(shortcut).toBeVisible()
  await shortcut.click()
  const historyDialog = page.locator('.change-history-dialog')
  await expect(historyDialog).toBeVisible()
  // Prefer the header close control: Escape is ignored while the dialog is busy/loading.
  await historyDialog.locator('.dialog-header__close').click()
  await expect(historyDialog).not.toBeVisible()
  await toggle.press('Space')
  await expect(shortcut).toHaveCount(0)
  await page.goto('/settings?tab=database&section=change_history')
  await expect(page.locator('#settings-change-history')).toBeVisible({timeout:30_000})
  await expect(page.locator('#settings-change-history').locator('.history-trigger')).toBeVisible()
  await page.unrouteAll({behavior:'wait'})
  } finally {
    await setSetting('sidebarChrome', priorChrome)
    await setSetting('showHistoryInAppBar', '0')
  }
})
