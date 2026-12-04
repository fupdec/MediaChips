#!/usr/bin/env node
/**
 * Records the data of the website demo (MEDIA_CHIPS_DEMO=1 build, src/demo/).
 *
 *   npm run demo:record -- --profile <folder> [--only-roots <dir,dir>] [--port 12339] [--pages 30] [--out demo-data]
 *
 * Prepare a small demo library in the real app first (freely licensed media, tags, chips, markers,
 * thumbnails), then point --profile at it: either a MediaChips data folder (config.json + app_storage/)
 * or one library folder (app_storage/<id>, the one holding db.sqlite). A library folder is recorded alone,
 * in a fresh data folder: the app's config.json (other libraries, keys) is not used.
 * Everything is copied to a temp folder first: the recording never writes to the source.
 * --only-roots keeps only the media under those folders in the copy (scripts/demo-library-prune.mjs).
 * --import adds the files of those folders that the library lacks to the copy, as the app's Add media does.
 * --seed adds tags, ratings, favorites and markers to the copy (scripts/demo-library-seed.json).
 *
 * The script runs the real server on that copy, opens the UI in headless Chromium, visits the pages
 * reachable from the home screen and saves:
 *   <out>/fixtures.json  every JSON /api response (src/demo/demoFixtures.ts)
 *   <out>/files.json     library file path / `video:<id>` -> /demo/files/<name> (src/demo/demo-sw.js)
 *   <out>/files/         the thumbnails, images and videos the pages asked for
 */
import {spawn, spawnSync} from 'node:child_process'
import {createHash} from 'node:crypto'
import fs from 'node:fs'
import {createConnection} from 'node:net'
import os from 'node:os'
import path from 'node:path'
import {pipeline} from 'node:stream/promises'
import {Readable} from 'node:stream'
import {fileURLToPath} from 'node:url'
import {parseArgs} from 'node:util'
import {applyDemoSettings, normalizeDemoRoots, pruneDemoLibrary} from './demo-library-prune.mjs'
import {applyDemoSeed, listImportFiles, mediaTypeForFile, planDemoSeed, readDemoSeed} from './demo-library-seed.mjs'

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..')
const FIXTURES_VERSION = 1
const MAX_VIDEO_BYTES = 80 * 1024 * 1024
/** Originals are downloaded up to this size and then shrunk (--video-height) below MAX_VIDEO_BYTES. */
const MAX_SOURCE_VIDEO_BYTES = 2 * 1024 * 1024 * 1024
const USAGE = 'Usage: npm run demo:record -- --profile <data or library folder> [--only-roots <dir,dir>] [--import <dir,dir>] [--seed <file.json>] [--video-height 720] [--port 12339] [--pages 30] [--out demo-data] [--headed]'
/** Not needed to record and not meant for the public demo. */
const LIBRARY_COPY_SKIP = new Set(['backups', '__MACOSX', '.DS_Store'])

// Set by readOptions() when run as a script; the exported helpers below do not use them.
let profileSource = ''
let port = 0
let maxPages = 0
let outDir = ''
let baseUrl = ''
let headed = false
let onlyRoots = []
let videoHeight = 0
let seedFile = ''
let importRoots = []

function readOptions() {
  const {values} = parseArgs({
    options: {
      profile: {type: 'string'},
      port: {type: 'string', default: '12339'},
      pages: {type: 'string', default: '30'},
      out: {type: 'string', default: 'demo-data'},
      headed: {type: 'boolean', default: false},
      'only-roots': {type: 'string', default: ''},
      'video-height': {type: 'string', default: '720'},
      seed: {type: 'string', default: ''},
      import: {type: 'string', default: ''},
    },
  })
  if (!values.profile) {
    console.error(USAGE)
    process.exit(1)
  }
  profileSource = path.resolve(values.profile)
  port = Number(values.port)
  maxPages = Number(values.pages)
  outDir = path.resolve(root, values.out)
  baseUrl = `http://127.0.0.1:${port}`
  headed = values.headed
  onlyRoots = normalizeDemoRoots(values['only-roots'])
  videoHeight = Number(values['video-height']) || 0
  seedFile = values.seed ? path.resolve(root, values.seed) : ''
  importRoots = normalizeDemoRoots(values.import)
  if (seedFile && !fs.existsSync(seedFile)) {
    console.error(`--seed: ${seedFile} does not exist.`)
    process.exit(1)
  }
  if (!isLibraryFolder(profileSource) && !fs.existsSync(path.join(profileSource, 'config.json'))) {
    console.error(`${profileSource} is neither a MediaChips data folder (config.json) nor a library folder (db.sqlite).`)
    process.exit(1)
  }
}

function isPortInUse(value) {
  return new Promise((resolve) => {
    const socket = createConnection({host: '127.0.0.1', port: value})
    socket.once('connect', () => {
      socket.destroy()
      resolve(true)
    })
    socket.once('error', () => resolve(false))
  })
}

function run(command, commandArgs) {
  const result = spawnSync(command, commandArgs, {cwd: root, stdio: 'inherit', shell: process.platform === 'win32'})
  if (result.status !== 0) process.exit(result.status ?? 1)
}

function isLibraryFolder(folder) {
  return fs.existsSync(path.join(folder, 'db.sqlite')) && !fs.existsSync(path.join(folder, 'config.json'))
}

/**
 * A private copy, so neither the server nor the recording can change the prepared library.
 * Returns the copy and the db.sqlite of its active library.
 */
function copyProfile() {
  const copy = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-demo-record-'))
  const configPath = path.join(copy, 'config.json')
  let config
  let libraryId
  if (isLibraryFolder(profileSource)) {
    libraryId = path.basename(profileSource)
    fs.cpSync(profileSource, path.join(copy, 'app_storage', libraryId), {
      recursive: true,
      filter: source => !LIBRARY_COPY_SKIP.has(path.basename(source)),
    })
    config = {databases: [{id: libraryId, name: 'Demo', active: true, createdAt: Date.now()}]}
  } else {
    fs.cpSync(profileSource, copy, {recursive: true})
    config = JSON.parse(fs.readFileSync(configPath, 'utf8'))
    libraryId = (config.databases || []).find(entry => entry.active)?.id || config.databases?.[0]?.id
  }
  fs.writeFileSync(configPath, JSON.stringify({
    ...config,
    port,
    allowLanAccess: '0',
    passwordProtection: '0',
    onboardingCompleted: '1',
    onboardingPaused: '0',
  }, null, 2))
  return {copy, database: path.join(copy, 'app_storage', String(libraryId), 'db.sqlite')}
}

function readLibraryPaths(Database, database) {
  const db = new Database(database, {readonly: true, fileMustExist: true})
  try {
    return db.prepare('SELECT path FROM media').all().map(row => row.path)
  } finally {
    db.close()
  }
}

/**
 * --import: adds missing files through POST /api/Task/addMedia, the call the Add media dialog makes, so the
 * copy gets the same rows, metadata and thumbnails as a real import. Originals are only read.
 */
async function importIntoCopy(database) {
  if (importRoots.length === 0) return
  const {default: Database} = await import('better-sqlite3')
  const files = listImportFiles(importRoots, readLibraryPaths(Database, database))
  const mediaTypes = await (await fetch(`${baseUrl}/api/MediaType`)).json()
  let added = 0
  for (const file of files) {
    const type = mediaTypeForFile(Array.isArray(mediaTypes) ? mediaTypes : [], file)
    if (!type) continue
    const response = await fetch(`${baseUrl}/api/Task/addMedia`, {
      method: 'POST',
      headers: {'content-type': 'application/json'},
      body: JSON.stringify({path: file, type, is_check_duplicates: false}),
    })
    if (response.status === 201) added += 1
    else console.warn(`[record] import ${path.basename(file)}: HTTP ${response.status} ${(await response.text()).slice(0, 160)}`)
  }
  console.log(`[record] --import: added ${added} of ${files.length} new files`)
}

/** Applies --seed through the running server, so tags and markers are created the way the app creates them. */
async function seedCopy(database) {
  if (!seedFile) return
  const {default: Database} = await import('better-sqlite3')
  const db = new Database(database, {readonly: true, fileMustExist: true})
  let rows
  try {
    const hasDuration = db.prepare("SELECT 1 FROM pragma_table_info('videoMetadata') WHERE name = 'duration'").get()
    rows = db.prepare(hasDuration
      ? 'SELECT m.id, m.path, m.mediaTypeId, v.duration FROM media m LEFT JOIN videoMetadata v ON v.mediaId = m.id'
      : 'SELECT id, path, mediaTypeId FROM media').all()
  } finally {
    db.close()
  }
  const plan = planDemoSeed(readDemoSeed(seedFile), rows)
  const result = await applyDemoSeed(baseUrl, plan)
  console.log(`[record] seed: ${result.tags} tags on ${result.media} media, ${result.marks} markers`)
}

/** Demo settings always; with --only-roots, trims the copy as well. */
async function prepareCopy(database) {
  if (!fs.existsSync(database)) throw new Error(`No library database at ${database}`)
  const {default: Database} = await import('better-sqlite3')
  const db = new Database(database)
  try {
    applyDemoSettings(db)
    if (onlyRoots.length === 0) return
    const result = pruneDemoLibrary(db, onlyRoots)
    console.log(`[record] --only-roots: kept ${result.keptMedia} media and ${result.keptTags} tags, removed ${result.media} media, ${result.tags} tags and ${result.categories} emptied tag categories`)
    if (result.keptMedia === 0) throw new Error('--only-roots left no media; check the folders')
  } finally {
    db.close()
  }
}

async function waitForServer(timeoutMs = 180_000) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`${baseUrl}/api/ping`)
      if (response.ok) return
    } catch {
      // not up yet
    }
    await new Promise((resolve) => setTimeout(resolve, 500))
  }
  throw new Error(`Server did not answer on ${baseUrl} within ${timeoutMs / 1000}s`)
}

/**
 * The demo is public: local folders (the recording profile, the owner's home) must not show up in
 * file paths, settings or URLs. Replaced in raw and URL-encoded form, longest first.
 */
export function createPathScrubber(replacements) {
  const pairs = []
  for (const [from, to] of replacements) {
    if (!from) continue
    pairs.push([from, to], [encodeURIComponent(from), encodeURIComponent(to)])
    if (from.includes('\\')) pairs.push([from.replace(/\\/g, '/'), to], [JSON.stringify(from).slice(1, -1), to])
  }
  pairs.sort((a, b) => b[0].length - a[0].length)
  return (text) => pairs.reduce((out, [from, to]) => out.split(from).join(to), text)
}

function fileName(key, contentType, fallbackExt = '') {
  const hash = createHash('sha1').update(key).digest('hex').slice(0, 16)
  const fromType = {
    'image/jpeg': '.jpg', 'image/png': '.png', 'image/webp': '.webp', 'image/gif': '.gif',
    'video/mp4': '.mp4', 'video/webm': '.webm', 'audio/mpeg': '.mp3', 'audio/mp4': '.m4a',
  }[String(contentType || '').split(';')[0].trim()]
  return `${hash}${fromType || fallbackExt}`
}

function createRecorder() {
  const entries = []
  const files = {}
  const videoIds = new Set()
  const skipped = new Map()
  const pending = new Set()

  const saveFile = async (key, response) => {
    if (files[key]) return
    const name = fileName(key, response.headers()['content-type'], path.extname(key))
    let body
    try {
      body = await response.body()
    } catch {
      // Chromium can evict a decoded image before response.body() runs.
      const retry = await fetch(response.url())
      if (!retry.ok) throw new Error(`File retry failed: HTTP ${retry.status}`)
      body = Buffer.from(await retry.arrayBuffer())
    }
    fs.writeFileSync(path.join(outDir, 'files', name), body)
    files[key] = `/demo/files/${name}`
  }

  const onResponse = async (response) => {
    const url = new URL(response.url())
    if (!url.pathname.startsWith('/api/') || url.origin !== baseUrl) return
    const request = response.request()

    if (/^\/api\/get-file\/?$/i.test(url.pathname)) {
      const key = url.searchParams.get('url')
      if (key && response.ok()) await saveFile(key, response)
      return
    }
    const video = /^\/api\/video\/(\d+)(?:\/|$)/i.exec(url.pathname)
    if (video) videoIds.add(video[1])
    if (/^\/api\/video\/\d+\/?$/i.test(url.pathname)) return

    const contentType = String(response.headers()['content-type'] || '')
    if (!contentType.includes('json') && !response.ok()) {
      skipped.set(url.pathname, contentType || 'no content-type')
      return
    }
    let data = null
    try {
      data = contentType.includes('json') ? await response.json() : await response.text() || null
    } catch {
      return
    }
    entries.push({
      method: request.method(),
      url: url.pathname + url.search,
      body: request.postData() ?? null,
      status: response.status(),
      data,
    })
  }

  return {
    entries,
    files,
    videoIds,
    skipped,
    listen(page) {
      page.on('response', (response) => {
        const task = onResponse(response).catch((error) => console.warn(`[record] ${response.url()}: ${error.message}`))
        pending.add(task)
        void task.finally(() => pending.delete(task))
      })
    },
    async settle() {
      await Promise.all([...pending])
    },
  }
}

/** Videos play through /api/video/<id> with byte ranges, so take the whole file straight from the server. */
function hasFfmpeg() {
  return spawnSync('ffmpeg', ['-version'], {stdio: 'ignore'}).status === 0
}

/** Web-friendly copy for the demo: at most `height` lines, H.264 + AAC, index up front for quick start. */
export function shrinkVideoArgs(input, output, height) {
  return [
    '-hide_banner', '-loglevel', 'error', '-y', '-i', input,
    '-vf', `scale=-2:'min(${height},ih)'`,
    '-c:v', 'libx264', '-preset', 'medium', '-crf', '28', '-pix_fmt', 'yuv420p',
    '-c:a', 'aac', '-b:a', '96k', '-ac', '2',
    '-movflags', '+faststart', output,
  ]
}

/** Downloads the video as the server streams it; returns the content type, or null when skipped. */
async function downloadVideo(id, file, maxBytes) {
  const response = await fetch(`${baseUrl}/api/video/${id}?source=direct`)
  const length = Number(response.headers.get('content-length') || 0)
  if (!response.ok || !response.body) {
    console.warn(`[record] video ${id}: HTTP ${response.status}, skipped`)
    return null
  }
  if (length > maxBytes) {
    console.warn(`[record] video ${id}: ${Math.round(length / 1e6)} MB is too big for the demo, skipped`)
    await response.body.cancel()
    return null
  }
  await pipeline(Readable.fromWeb(response.body), fs.createWriteStream(file))
  return response.headers.get('content-type')
}

/**
 * @param {Map<string, string>} sources video id -> library file path; when shrinking, ffmpeg reads a local
 *   original directly instead of pulling gigabytes of 4K through the server.
 */
async function saveVideos(recorder, sources) {
  const shrink = videoHeight > 0 && hasFfmpeg()
  if (videoHeight > 0 && !shrink) console.warn('[record] ffmpeg not found: videos are kept as they are')
  let before = 0
  let after = 0
  for (const id of recorder.videoIds) {
    const key = `video:${id}`
    const name = fileName(key, 'video/mp4', '.mp4')
    const target = path.join(outDir, 'files', name)
    const local = sources.get(String(id))
    const source = shrink && local && fs.existsSync(local) ? local : `${target}.source`
    try {
      if (source !== local) {
        const type = await downloadVideo(id, shrink ? source : target, shrink ? MAX_SOURCE_VIDEO_BYTES : MAX_VIDEO_BYTES)
        if (type === null) continue
      }
    } catch (error) {
      console.warn(`[record] video ${id}: download failed (${error?.cause?.code || error?.message}), skipped`)
      fs.rmSync(shrink ? source : target, {force: true})
      continue
    }
    if (shrink) {
      const result = spawnSync('ffmpeg', shrinkVideoArgs(source, target, videoHeight), {stdio: ['ignore', 'ignore', 'inherit']})
      before += fs.statSync(source).size
      if (source !== local) fs.rmSync(source, {force: true})
      if (result.status !== 0 || !fs.existsSync(target)) {
        console.warn(`[record] video ${id}: ffmpeg failed, skipped`)
        fs.rmSync(target, {force: true})
        continue
      }
      after += fs.statSync(target).size
    }
    if (fs.statSync(target).size > MAX_VIDEO_BYTES) {
      console.warn(`[record] video ${id}: still over ${MAX_VIDEO_BYTES / 1e6} MB, skipped`)
      fs.rmSync(target, {force: true})
      continue
    }
    recorder.files[key] = `/demo/files/${name}`
  }
  if (shrink && before) console.log(`[record] videos shrunk to ${videoHeight}p: ${Math.round(before / 1e6)} MB -> ${Math.round(after / 1e6)} MB`)
}

const SHRINK_VIDEO_OVER = 8 * 1024 * 1024
const SHRINK_IMAGE_OVER = 1.5 * 1024 * 1024
const MAX_IMAGE_SIDE = 2560

/**
 * The player and full-size views load originals through /api/get-file: shrink the big ones in place, as
 * saveVideos() does, so a 4K library does not turn into a gigabyte of static files.
 */
async function shrinkSavedFiles(recorder) {
  if (videoHeight <= 0) return
  const ffmpeg = hasFfmpeg()
  const {default: sharp} = await import('sharp')
  let before = 0
  let after = 0
  for (const [key, url] of Object.entries(recorder.files)) {
    if (key.startsWith('video:')) continue
    const file = path.join(outDir, 'files', path.basename(url))
    const size = fs.statSync(file).size
    const ext = path.extname(file).toLowerCase()
    const temp = `${file}.shrink${ext}`
    try {
      if (['.mp4', '.mov', '.m4v'].includes(ext) && size > SHRINK_VIDEO_OVER && ffmpeg) {
        const result = spawnSync('ffmpeg', shrinkVideoArgs(file, temp, videoHeight), {stdio: ['ignore', 'ignore', 'inherit']})
        if (result.status !== 0) throw new Error('ffmpeg failed')
      } else if (['.jpg', '.jpeg', '.webp', '.png'].includes(ext) && size > SHRINK_IMAGE_OVER) {
        const image = sharp(file).rotate().resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, {fit: 'inside', withoutEnlargement: true})
        if (ext === '.png') await image.png({compressionLevel: 9}).toFile(temp)
        else if (ext === '.webp') await image.webp({quality: 80}).toFile(temp)
        else await image.jpeg({quality: 82, mozjpeg: true}).toFile(temp)
      } else {
        continue
      }
      const shrunk = fs.statSync(temp).size
      if (shrunk < size) {
        fs.renameSync(temp, file)
        before += size
        after += shrunk
      }
    } catch (error) {
      console.warn(`[record] could not shrink ${path.basename(file)}: ${error.message}`)
    } finally {
      fs.rmSync(temp, {force: true})
    }
  }
  if (before) console.log(`[record] originals shrunk: ${Math.round(before / 1e6)} MB -> ${Math.round(after / 1e6)} MB`)
}

const HOVER_CARDS = 16
const HOVER_MS = 1800

/**
 * Hover previews and the player only load on interaction: hover the cards (video clip, storyboard) and
 * open the first one (player data, markers), so the demo has them too.
 */
async function exerciseCards(page) {
  const cards = await page.locator('[data-item-id]').all()
  for (const card of cards.slice(0, HOVER_CARDS)) {
    if (!(await card.isVisible().catch(() => false))) continue
    await card.scrollIntoViewIfNeeded().catch(() => {})
    await card.hover({timeout: 2_000}).catch(() => {})
    await page.waitForTimeout(HOVER_MS)
  }
  const first = cards[0]
  if (first && await first.isVisible().catch(() => false)) {
    // A single click opens the item (player or image viewer); a double click would open the editor.
    await first.click({timeout: 2_000}).catch(() => {})
    await page.waitForLoadState('networkidle').catch(() => {})
    await page.waitForTimeout(1_500)
    await page.keyboard.press('Escape').catch(() => {})
    await page.waitForLoadState('networkidle').catch(() => {})
  }
}

/** Scrolls until the grid stops asking for more, so every page of an infinite list is recorded. */
async function scrollToEnd(page, recorder) {
  const viewport = page.viewportSize() || {width: 1440, height: 900}
  await page.mouse.move(viewport.width / 2, viewport.height / 2)
  // Background polling records answers all the time; only list pages say the grid grew.
  const pages = () => recorder.entries.filter(entry => /^\/api\/media\/items$/i.test(entry.url)).length
  let quiet = 0
  for (let i = 0; i < 40 && quiet < 2; i += 1) {
    const before = pages()
    await page.mouse.wheel(0, 2500)
    await page.waitForLoadState('networkidle', {timeout: 2000}).catch(() => {})
    await page.waitForTimeout(300)
    await recorder.settle()
    quiet = pages() === before ? quiet + 1 : 0
  }
}

/**
 * Later pages of every recorded list, in the shape the grid asks for them while scrolling. Wheel scrolling
 * misses some, and a shuffled list reorders on every request, so the pages are cut from one full answer
 * after the recorded first page: every item once, none repeated.
 */
async function recordRemainingPages(page, recorder) {
  const isList = entry => /^\/api\/media\/items$/i.test(entry.url) && entry.body
  const firstPages = recorder.entries.filter(isList).filter((entry) => {
    const body = JSON.parse(entry.body)
    return Number(body.page) === 1 && !(body.ids || []).length && Number(entry.data?.pages) > 1
  })
  let added = 0
  for (const entry of firstPages) {
    const body = JSON.parse(entry.body)
    const limit = Number(body.limit) || 24
    const total = Number(entry.data.total) || limit * Number(entry.data.pages)
    const all = await page.evaluate(async (request) => {
      const response = await fetch('/api/media/items', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(request)})
      return response.json()
    }, {...body, page: 1, limit: total, skipTotals: true})
    const shown = new Set(entry.data.items.map(item => item.id))
    const rest = (all?.items || []).filter(item => !shown.has(item.id))
    for (let index = 0; index * limit < rest.length; index += 1) {
      const request = {...body, page: index + 2, skipTotals: true}
      const key = canonicalJson(request)
      // A page the crawl recorded may come from another shuffle: replace it.
      for (let i = recorder.entries.length - 1; i >= 0; i -= 1) {
        if (isList(recorder.entries[i]) && canonicalJson(recorder.entries[i].body) === key) recorder.entries.splice(i, 1)
      }
      recorder.entries.push({
        method: 'POST',
        url: '/api/media/items',
        body: JSON.stringify(request),
        status: 200,
        data: {
          items: rest.slice(index * limit, (index + 1) * limit),
          total: null, totalFiltered: null, totalFilesize: null, page: index + 2, limit,
        },
      })
      added += 1
    }
  }
  await recorder.settle()
  if (added) console.log(`[record] cut ${added} later list pages from full lists`)
}

function canonicalJson(value) {
  const sort = (item) => Array.isArray(item) ? item.map(sort)
    : item && typeof item === 'object' ? Object.fromEntries(Object.keys(item).sort().map(key => [key, sort(item[key])])) : item
  return JSON.stringify(sort(typeof value === 'string' ? JSON.parse(value) : value))
}

async function crawl(page, recorder) {
  const queue = ['/', '/media?mediaTypeId=1', '/media?mediaTypeId=2', '/playlists', '/markers', '/tags']
  const seen = new Set(queue)
  let visited = 0
  while (queue.length && visited < maxPages) {
    const route = queue.shift()
    visited += 1
    console.log(`[record] ${visited}/${maxPages} ${route}`)
    await page.goto(`${baseUrl}${route}`, {waitUntil: 'networkidle', timeout: 10_000}).catch(() => {})
    // Lazy grids load the next rows and their thumbnails while scrolling.
    await scrollToEnd(page, recorder)
    await page.mouse.wheel(0, -100_000)
    if (route.startsWith('/media?')) {
      const first = page.locator('.item').first()
      if (await first.isVisible().catch(() => false)) {
        await first.locator('.item_preview').click({timeout: 3000}).catch(() => {})
        await page.waitForTimeout(1500)
        await page.keyboard.press('Escape')
      }
    }
    await exerciseCards(page)
    const links = await page.$$eval('a[href]', (anchors) => anchors.map((anchor) => anchor.getAttribute('href') || ''))
    for (const href of links) {
      if (!href.startsWith('/') || href.startsWith('//') || href.startsWith('/api/')) continue
      if (seen.has(href)) continue
      seen.add(href)
      queue.push(href)
    }
  }
}

async function main() {
  readOptions()
  if (await isPortInUse(port)) {
    console.error(`Port ${port} is busy. Pass another one with --port.`)
    process.exit(1)
  }
  if (!fs.existsSync(path.join(root, 'dist', 'index.html'))) run('npm', ['run', 'build:app'])
  run('node', ['scripts/run-server.mjs', '--prepare'])

  const {copy: profile, database} = copyProfile()
  try {
    await prepareCopy(database)
  } catch (error) {
    fs.rmSync(profile, {recursive: true, force: true})
    throw error
  }
  const server = spawn('node', ['.backend-build/app/server.js'], {
    cwd: root,
    stdio: ['ignore', 'ignore', 'inherit'],
    env: {...process.env, NODE_ENV: 'production', MEDIA_CHIPS_DATA_DIR: profile},
  })
  const cleanup = () => {
    if (!server.killed) server.kill('SIGTERM')
    fs.rmSync(profile, {recursive: true, force: true})
  }
  process.on('SIGINT', () => {
    cleanup()
    process.exit(130)
  })

  try {
    await waitForServer()
    await importIntoCopy(database)
    await seedCopy(database)
    fs.rmSync(outDir, {recursive: true, force: true})
    fs.mkdirSync(path.join(outDir, 'files'), {recursive: true})

    const {chromium} = await import('@playwright/test')
    const browser = await chromium.launch({headless: !headed})
    const context = await browser.newContext({serviceWorkers: 'block', viewport: {width: 1440, height: 900}})
    const page = await context.newPage()
    const recorder = createRecorder()
    recorder.listen(page)
    await crawl(page, recorder)
    await recordRemainingPages(page, recorder)
    // The recording UI can skip polling when it already knows the server address.
    await page.evaluate(() => fetch('/api/ping').then(response => response.json()))
    const media = new Map()
    for (const entry of recorder.entries) {
      if (!/^\/api\/media\/items$/i.test(entry.url)) continue
      for (const item of entry.data?.items || []) media.set(item.id, item)
    }
    const libraryPath = String(recorder.entries.find(entry => /^\/api\/config$/i.test(entry.url))?.data?.path || '')
    for (const item of media.values()) {
      const isVideo = ['mp4', 'webm'].includes(String(item.ext || '').replace(/^\./, '').toLowerCase())
      if (isVideo) recorder.videoIds.add(String(item.id))
      const urls = [`/api/Media/${item.id}`, `/api/Mark/video/${item.id}`]
      // Cards of pages the crawl never scrolled to still need their thumbnails.
      if (libraryPath) {
        const thumb = path.join(libraryPath, 'media', isVideo ? 'videos' : 'images', 'thumbs', `${item.id}.jpg`)
        urls.push(`/api/get-file?url=${encodeURIComponent(thumb)}`)
      }
      if (isVideo) urls.push(`/api/VideoMetadata/${item.id}`)
      else urls.push(`/api/get-file?url=${encodeURIComponent(item.path)}`)
      await page.evaluate(async (urls) => {
        for (const url of urls) await fetch(url).then(response => response.arrayBuffer())
      }, urls)
    }
    await recorder.settle()
    await browser.close()
    const videoSources = new Map([...media.values()].map(item => [String(item.id), String(item.path || '')]))
    await saveVideos(recorder, videoSources)
    await shrinkSavedFiles(recorder)

    const serverConfig = recorder.entries.find(entry => /^\/api\/config$/i.test(entry.url))?.data || {}
    const addresses = [serverConfig.ip, ...(serverConfig.ips || []), serverConfig.hostname].filter(Boolean)
    const scrub = createPathScrubber([
      ...addresses.flatMap(address => [[`http://${address}:${port}`, ''], [String(address), 'localhost']]),
      [profile, '/home/demo/MediaChips'],
      [fs.realpathSync(profile), '/home/demo/MediaChips'],
      [profileSource, '/home/demo/MediaChips'],
      [os.hostname(), 'demo-host'],
      [baseUrl, ''],
      [os.homedir(), '/home/demo'],
    ])
    fs.writeFileSync(path.join(outDir, 'fixtures.json'), scrub(JSON.stringify({
      version: FIXTURES_VERSION,
      recordedAt: new Date().toISOString(),
      entries: recorder.entries,
    })))
    fs.writeFileSync(path.join(outDir, 'files.json'), scrub(JSON.stringify(recorder.files, null, 2)))

    const bytes = fs.readdirSync(path.join(outDir, 'files'))
      .reduce((sum, name) => sum + fs.statSync(path.join(outDir, 'files', name)).size, 0)
    console.log(`[record] ${recorder.entries.length} API responses, ${Object.keys(recorder.files).length} files (${Math.round(bytes / 1e6)} MB) -> ${path.relative(root, outDir)}/`)
    for (const [pathname, type] of recorder.skipped) console.log(`[record] not recorded (${type}): ${pathname}`)
  } finally {
    cleanup()
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main()
