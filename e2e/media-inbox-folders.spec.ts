import {test, expect, type APIRequestContext} from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import {
  bulkImportRoots,
  createWatchedFolder,
  disableFeatureHints,
  dismissOnboardingIfVisible,
  listMediaItems,
  waitForAppShell,
  writeTinyJpegDir,
} from './helpers'

async function folderLinks(request: APIRequestContext) {
  return await (await request.get('/api/MediaTypesInWatchedFolders')).json() as Array<{
    folderId: number
    mediaTypeId?: number
    mediaType?: {id?: number}
    watchedFolder?: {id?: number; name?: string; path?: string; watch?: boolean | number}
  }>
}

function folderWatch(links: Awaited<ReturnType<typeof folderLinks>>, folderId: number) {
  return links.find(link => Number(link.folderId) === folderId)?.watchedFolder?.watch
}

function folderTypeIds(links: Awaited<ReturnType<typeof folderLinks>>, folderId: number) {
  return links
    .filter(link => Number(link.folderId) === folderId)
    .map(link => Number(link.mediaType?.id ?? link.mediaTypeId))
    .filter(id => Number.isFinite(id))
    .sort((a, b) => a - b)
}

test('Inbox Folders tab pauses, retargets and removes a folder without touching files or cards', async ({page, request}) => {
  const {dir, cleanup} = writeTinyJpegDir(1, 'mc-inbox-folders-')
  const folderName = `Inbox e2e ${path.basename(dir)}`
  const storedWatch = await (await request.get('/api/Setting/watchFolders')).text()
  const priorWatch = (storedWatch ? JSON.parse(storedWatch)?.value : null) ?? '0'
  let folderId: number | undefined
  try {
    expect((await request.put('/api/Setting/watchFolders', {data: {value: '1'}})).ok()).toBe(true)
    const types = await (await request.get('/api/MediaType')).json() as Array<{id: number; type?: string; hidden?: boolean}>
    const video = types.find(type => String(type.type || '').toLowerCase() === 'video')
    const image = types.find(type => String(type.type || '').toLowerCase() === 'image')
    expect(video?.id && image?.id).toBeTruthy()
    await bulkImportRoots(request, {type: image!.id, roots: [dir]})
    const imported = await listMediaItems(request, {mediaTypeId: image!.id, limit: 20})
    const cards = (imported.items || imported.results || []) as Array<{id: number; path?: string}>
    const card = cards.find(item => String(item.path || '').startsWith(dir))
    expect(card?.id).toBeTruthy()
    const mediaBefore = await (await request.get(`/api/Media/${card!.id}`)).json()
    const filesBefore = fs.readdirSync(dir).sort()

    await createWatchedFolder(request, {path: dir, types: [video!.id, image!.id], name: folderName})
    const links = await folderLinks(request)
    const folder = links.find(link => link.watchedFolder?.path === dir || link.watchedFolder?.name === folderName)
    expect(folder?.folderId).toBeTruthy()
    folderId = Number(folder!.folderId)

    await disableFeatureHints(page)
    await page.goto('/media?mediaTypeId=1')
    await waitForAppShell(page)
    await dismissOnboardingIfVisible(page)
    const inboxNav = page.getByRole('button', {name: /^(Inbox|Входящие)$/})
      .or(page.getByRole('listitem', {name: /^(Inbox|Входящие)$/}))
    await inboxNav.click()
    const inbox = page.locator('.v-dialog').filter({has: page.locator('.media-inbox__body')})
    await expect(inbox).toBeVisible()
    await inbox.getByRole('tab', {name: /^(Folders|Папки)$/}).click()
    const cardUi = inbox.locator('.media-inbox-folder').filter({hasText: folderName})
    await expect(cardUi).toBeVisible()

    const watchSwitch = cardUi.getByRole('checkbox')
    await expect(watchSwitch).toBeChecked()
    await expect(cardUi.getByText(/^(Watching|Отслеживается)$/)).toBeVisible()
    const paused = page.waitForResponse(response =>
      response.url().includes(`/api/WatchedFolder/${folderId}`) && response.request().method() === 'PUT')
    await watchSwitch.click()
    expect((await paused).ok()).toBe(true)
    await expect(watchSwitch).not.toBeChecked()
    await expect(cardUi.getByText(/^(Paused|Пауза)$/)).toBeVisible()
    expect(folderWatch(await folderLinks(request), folderId)).toBeFalsy()

    const resumed = page.waitForResponse(response =>
      response.url().includes(`/api/WatchedFolder/${folderId}`) && response.request().method() === 'PUT')
    await watchSwitch.click()
    expect((await resumed).ok()).toBe(true)
    await expect(watchSwitch).toBeChecked()
    await expect(cardUi.getByText(/^(Watching|Отслеживается)$/)).toBeVisible()
    expect(Boolean(folderWatch(await folderLinks(request), folderId))).toBe(true)

    const videosChip = cardUi.locator('.v-chip').filter({hasText: /^(Videos|Видео)$/})
    await expect(videosChip).toHaveAttribute('aria-pressed', 'true')
    const typesOff = page.waitForResponse(response =>
      response.url().includes(`/api/WatchedFolder/${folderId}`) && response.request().method() === 'PUT')
    await videosChip.click()
    expect((await typesOff).ok()).toBe(true)
    await expect(videosChip).toHaveAttribute('aria-pressed', 'false')
    expect(folderTypeIds(await folderLinks(request), folderId)).toEqual([image!.id])
    const typesOn = page.waitForResponse(response =>
      response.url().includes(`/api/WatchedFolder/${folderId}`) && response.request().method() === 'PUT')
    await videosChip.click()
    expect((await typesOn).ok()).toBe(true)
    await expect(videosChip).toHaveAttribute('aria-pressed', 'true')
    expect(folderTypeIds(await folderLinks(request), folderId)).toEqual([video!.id, image!.id].sort((a, b) => a - b))

    await cardUi.getByRole('button', {name: /^(Remove from watched folders|Убрать из отслеживаемых)$/}).click()
    const confirm = page.locator('.confirm-dialog')
    await expect(confirm).toBeVisible()
    await confirm.getByRole('button', {name: /^(Cancel|Отмена)$/}).click()
    await expect(confirm).toBeHidden()
    await expect(cardUi).toBeVisible()
    expect((await folderLinks(request)).some(link => Number(link.folderId) === folderId)).toBe(true)

    await cardUi.getByRole('button', {name: /^(Remove from watched folders|Убрать из отслеживаемых)$/}).click()
    await expect(confirm).toBeVisible()
    const removed = page.waitForResponse(response =>
      response.url().includes(`/api/WatchedFolder/${folderId}`) && response.request().method() === 'DELETE')
    await confirm.getByRole('button', {name: /^(Remove|Удалить)$/}).click()
    expect((await removed).ok()).toBe(true)
    await expect(cardUi).toBeHidden()

    expect(fs.readdirSync(dir).sort()).toEqual(filesBefore)
    expect(fs.existsSync(path.join(dir, filesBefore[0]))).toBe(true)
    const mediaAfter = await (await request.get(`/api/Media/${card!.id}`)).json()
    expect(mediaAfter).toMatchObject({id: mediaBefore.id, path: mediaBefore.path})
    const remaining = await folderLinks(request)
    expect(remaining.some(link => Number(link.folderId) === folderId)).toBe(false)
  } finally {
    if (folderId) await request.delete(`/api/WatchedFolder/${folderId}`).catch(() => {})
    await request.put('/api/Setting/watchFolders', {data: {value: priorWatch}}).catch(() => {})
    cleanup()
  }
})
