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

test('custom sections keep a chosen card picture ratio after save and reopen', async ({page}) => {
  await disableFeatureHints(page, {locale: 'ru'})
  await forceAppLocale(page, 'ru')
  const created = await page.request.post('/api/MediaType', {data: {
    name: 'Aspect E2E', extensions: 'mcaspect', type: 'image', imageAspectRatio: null,
  }})
  expect(created.ok()).toBe(true)
  const {id} = await created.json() as {id: number}
  try {
    await page.goto('/settings?tab=library&section=media_types')
    await waitForAppShell(page)
    await dismissOnboardingIfVisible(page)
    const section = page.locator('.media-types-settings')
    const dialog = page.locator('.v-dialog:visible').last()
    await section.getByText('Aspect E2E', {exact: true}).click()
    await expect(dialog.getByRole('button', {name: 'Авто'})).toHaveAttribute('aria-pressed', 'true')
    await dialog.getByRole('button', {name: '5:8'}).click()
    await expect(dialog.getByRole('button', {name: '5:8'})).toHaveAttribute('aria-pressed', 'true')
    const saved = page.waitForResponse(response =>
      response.url().includes('/api/MediaType/' + id) && response.request().method() === 'PUT')
    await dialog.getByRole('button', {name: 'Сохранить'}).click()
    expect((await saved).ok()).toBe(true)
    await expect(dialog).toBeHidden()
    expect((await (await page.request.get('/api/MediaType/' + id)).json()).imageAspectRatio).toBeCloseTo(5 / 8)
    await section.getByText('Aspect E2E', {exact: true}).click()
    await expect(dialog.getByRole('button', {name: '5:8'})).toHaveAttribute('aria-pressed', 'true')
    await dialog.getByRole('button', {name: 'Своё'}).click()
    await dialog.getByLabel('Ширина').fill('4')
    await dialog.getByLabel('Высота').fill('5')
    const savedCustom = page.waitForResponse(response =>
      response.url().includes('/api/MediaType/' + id) && response.request().method() === 'PUT')
    await dialog.getByRole('button', {name: 'Сохранить'}).click()
    expect((await savedCustom).ok()).toBe(true)
    expect((await (await page.request.get('/api/MediaType/' + id)).json()).imageAspectRatio).toBeCloseTo(4 / 5)
    await section.getByText('Aspect E2E', {exact: true}).click()
    await expect(dialog.getByRole('button', {name: 'Своё'})).toHaveAttribute('aria-pressed', 'true')
    await expect(dialog.getByLabel('Ширина')).toHaveValue('4')
    await expect(dialog.getByLabel('Высота')).toHaveValue('5')
    await dialog.locator('.dialog-header__close').first().click()
  } finally {
    expect((await page.request.delete('/api/MediaType/' + id)).ok()).toBe(true)
  }
})
