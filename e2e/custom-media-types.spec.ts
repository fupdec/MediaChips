import {test, expect} from '@playwright/test'
import {disableFeatureHints, dismissOnboardingIfVisible, forceAppLocale, waitForAppShell} from './helpers'

test('custom sections accept extensions with Enter and retain their chosen kind', async ({page}) => {
  await disableFeatureHints(page, {locale: 'ru'})
  await forceAppLocale(page, 'ru')
  await page.goto('/settings?tab=library&section=media_types')
  await waitForAppShell(page)
  await dismissOnboardingIfVisible(page)

  const section = page.locator('.media-types-settings')
  const dialog = page.locator('.v-dialog:visible').last()
  const kind = (label: string) => dialog.getByRole('radio', {name: new RegExp(`^${label}`)})
  const name = dialog.getByRole('textbox', {name: 'Имя'})
  const extensions = dialog.getByRole('combobox', {name: 'Расширения'})
  const chooseKind = async (label: string) => {
    await kind(label).click()
    await expect(kind(label)).toBeChecked()
  }
  const addExtension = async (value: string) => {
    await extensions.fill(value)
    await extensions.press('Enter')
    await expect(dialog.locator('.v-chip').getByText(value, {exact: true})).toBeVisible()
  }
  await section.getByText('Видео', {exact: true}).click()
  await expect(name).toBeVisible()
  await expect(dialog.getByRole('radio')).toHaveCount(0)
  await dialog.locator('.dialog-header__close').first().click()
  await section.getByRole('button', {name: 'Добавить'}).click()
  await name.fill('MediaChips type E2E')
  await chooseKind('Тексты')
  await addExtension('mcqa')
  const created = page.waitForResponse(response =>
    response.url().endsWith('/api/MediaType') && response.request().method() === 'POST')
  await dialog.getByRole('button', {name: 'Добавить'}).click()
  const {id} = await (await created).json()
  await section.getByText('MediaChips type E2E', {exact: true}).click()
  await expect(kind('Тексты')).toBeEnabled()
  await name.fill('Documents E2E')
  await chooseKind('Файлы')
  await addExtension('zip')
  await addExtension('txt')
  await expect(dialog.getByText(/Уже используются: .*txt/)).toBeVisible()
  await dialog.getByRole('button', {name: 'Сохранить'}).click()
  await section.getByText('Documents E2E', {exact: true}).click()
  await expect(kind('Файлы')).toBeChecked()
  await expect(dialog.locator('.v-chip')).toHaveCount(3)
  await dialog.locator('.dialog-header__close').first().click()
  expect((await page.request.delete('/api/MediaType/' + id)).ok()).toBe(true)
})
