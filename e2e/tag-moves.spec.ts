import {test, expect} from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import {disableFeatureHints, getImageMediaType, writeTinyJpegDir, bulkImportRoots, listMediaItems} from './helpers'

test('organizes local originals, restores and retries an occupied path without replacing it', async ({page, request}) => {
  const fixture = writeTinyJpegDir(1, 'mc-tags-')
  try {
    const type = await getImageMediaType(request)
    const source = path.join(fixture.dir, 'smoke-000.jpg')
    const original = await page.screenshot({type: 'jpeg'})
    fs.writeFileSync(source, original)
    const inode = fs.statSync(source).ino
    const root = path.join(fixture.dir, 'sorted')
    fs.mkdirSync(root)
    const target = path.join(root, 'Paris', 'smoke-000.jpg')
    await bulkImportRoots(request, {type, roots: [fixture.dir]})
    const cards = async () => {
      const list = await listMediaItems(request, {mediaTypeId: type.id})
      return (list.results || list.items) as {id: number; path: string}[]
    }
    const card = (await cards()).find(item => item.path === source)!
    const metas = await (await request.get('/api/Meta')).json()
    const meta = metas.find((m: {name: string}) => m.name === 'Studio')
    const tags = await (await request.post('/api/Tag', {data: [{metaId: meta.id, name: 'Paris'}]})).json()
    expect((await request.post('/api/TagsInMedia/createOne', {
      data: {mediaId: card.id, tagId: tags[0].id, metaId: meta.id},
    })).ok()).toBeTruthy()
    await disableFeatureHints(page, {locale: 'ru'})
    page.setDefaultTimeout(6000)

    await page.goto('/media?mediaTypeId=' + type.id)
    const organize = async () => {
      // Other specs share this library: names repeat, and the virtual grid may not have rendered this card yet.
      const item = page.locator(`[data-item-id="${card.id}"]`)
      await expect(page.locator('[data-item-id]').first()).toBeVisible()
      await page.mouse.move(640, 500)
      await expect(async () => {
        if (!await item.count()) await page.mouse.wheel(0, 600)
        await expect(item).toBeVisible({timeout: 150})
      }).toPass({timeout: 15_000, intervals: [50]})
      await item.click({button: 'right'})
      await page.getByText('Операции с файлом', {exact: true}).hover()
      await page.getByText('Разложить по папкам по тегам…').click()
    }
    await organize()
    const dialog = page.getByRole('dialog').last()
    await dialog.getByRole('textbox').fill(root)
    await dialog.getByText('Studio', {exact: true}).click()
    const verify = async (file: string) => {
      await expect.poll(async () => (await cards()).find(item => item.id === card.id)?.path).toBe(file)
      expect(fs.readFileSync(file).equals(original)).toBe(true)
      expect(fs.statSync(file).ino).toBe(inode)
    }
    const move = async () => {
      await expect(dialog).toContainText(target)
      const submit = dialog.getByRole('button', {name: 'Переместить', exact: true})
      await expect(submit).toBeDisabled()
      expect(fs.existsSync(target)).toBe(false)
      await dialog.getByText('Создать недостающие папки и переместить выбранные оригиналы').click()
      await submit.click()
      await expect(dialog).toBeHidden()
      await verify(target)
      expect(fs.existsSync(source)).toBe(false)
    }
    const history = async () => {
      await page.reload()
      await organize()
      await dialog.getByText('История перемещений').click()
      await dialog.locator('.v-expansion-panel-title').first().click()
      await expect(dialog).toContainText(target)
    }
    const restore = async () => {
      const button = dialog.getByRole('button', {name: 'Восстановить', exact: true})
      await expect(button).toBeDisabled()
      await dialog.getByText(/Вернуть оригиналы на прежние места/).click()
      await button.click()
    }
    await move()
    await history()
    await restore()
    await verify(source)
    expect(fs.existsSync(target)).toBe(false)
    await page.reload()
    await organize()
    await move()
    const blocker = Buffer.from('independent file at old location')
    fs.writeFileSync(source, blocker, {flag: 'wx'})
    await history()
    await restore()
    await expect(dialog).toContainText(/Файл или папка уже существует/)
    await verify(target)
    expect(fs.readFileSync(source).equals(blocker)).toBe(true)
    await page.screenshot({path: test.info().outputPath('conflict.png'), animations: 'disabled'})
    const saved = path.join(fixture.dir, 'saved')
    fs.renameSync(source, saved)
    await restore()
    await verify(source)
    expect(fs.existsSync(target)).toBe(false)
    expect(fs.readFileSync(saved).equals(blocker)).toBe(true)
    await history()
    await expect(dialog.getByText(/Вернуть оригиналы на прежние места/)).toHaveCount(0)
    await page.screenshot({path: test.info().outputPath('restored.png'), animations: 'disabled'})
  } finally {
    fixture.cleanup()
  }
})
