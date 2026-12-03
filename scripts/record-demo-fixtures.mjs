#!/usr/bin/env node
/**
 * Records the data of the website demo (MEDIA_CHIPS_DEMO=1 build, src/demo/).
 *
 *   npm run demo:record -- --profile <MediaChips data folder> [--port 12339] [--pages 30] [--out demo-data]
 *
 * Prepare a small demo library in the real app first (freely licensed media, tags, chips, markers,
 * thumbnails), then point --profile at its data folder (the one holding config.json and databases/).
 * The profile is copied to a temp folder: the recording never writes to it.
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

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..')
const FIXTURES_VERSION = 1
const MAX_VIDEO_BYTES = 80 * 1024 * 1024
const USAGE = 'Usage: npm run demo:record -- --profile <MediaChips data folder> [--port 12339] [--pages 30] [--out demo-data] [--headed]'

// Set by readOptions() when run as a script; the exported helpers below do not use them.
let profileSource = ''
let port = 0
let maxPages = 0
let outDir = ''
let baseUrl = ''
let headed = false

function readOptions() {
  const {values} = parseArgs({
    options: {
      profile: {type: 'string'},
      port: {type: 'string', default: '12339'},
      pages: {type: 'string', default: '30'},
      out: {type: 'string', default: 'demo-data'},
      headed: {type: 'boolean', default: false},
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
  if (!fs.existsSync(path.join(profileSource, 'config.json'))) {
    console.error(`${profileSource} is not a MediaChips data folder (config.json is missing).`)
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

/** A private copy, so neither the server nor the recording can change the prepared library. */
function copyProfile() {
  const copy = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-demo-record-'))
  fs.cpSync(profileSource, copy, {recursive: true})
  const configPath = path.join(copy, 'config.json')
  const config = JSON.parse(fs.readFileSync(configPath, 'utf8'))
  fs.writeFileSync(configPath, JSON.stringify({
    ...config,
    port,
    allowLanAccess: '0',
    passwordProtection: '0',
    onboardingCompleted: '1',
    onboardingPaused: '0',
  }, null, 2))
  return copy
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
async function saveVideos(recorder) {
  for (const id of recorder.videoIds) {
    const key = `video:${id}`
    const response = await fetch(`${baseUrl}/api/video/${id}?source=direct`)
    const length = Number(response.headers.get('content-length') || 0)
    if (!response.ok || !response.body) {
      console.warn(`[record] video ${id}: HTTP ${response.status}, skipped`)
      continue
    }
    if (length > MAX_VIDEO_BYTES) {
      console.warn(`[record] video ${id}: ${Math.round(length / 1e6)} MB is too big for the demo, skipped`)
      await response.body.cancel()
      continue
    }
    const name = fileName(key, response.headers.get('content-type'), '.mp4')
    await pipeline(Readable.fromWeb(response.body), fs.createWriteStream(path.join(outDir, 'files', name)))
    recorder.files[key] = `/demo/files/${name}`
  }
}

async function crawl(page) {
  const queue = ['/', '/media?mediaTypeId=1', '/media?mediaTypeId=2', '/playlists', '/markers', '/tags']
  const seen = new Set(queue)
  let visited = 0
  while (queue.length && visited < maxPages) {
    const route = queue.shift()
    visited += 1
    console.log(`[record] ${visited}/${maxPages} ${route}`)
    await page.goto(`${baseUrl}${route}`, {waitUntil: 'networkidle', timeout: 10_000}).catch(() => {})
    // Lazy grids load the next rows and their thumbnails while scrolling.
    for (let i = 0; i < 3; i += 1) {
      await page.mouse.wheel(0, 1500)
      await page.waitForLoadState('networkidle', {timeout: 2000}).catch(() => {})
    }
    if (route.startsWith('/media?')) {
      const first = page.locator('.item').first()
      if (await first.isVisible().catch(() => false)) {
        await first.locator('.item_preview').click({timeout: 3000}).catch(() => {})
        await page.waitForTimeout(1500)
        await page.keyboard.press('Escape')
      }
    }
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

  const profile = copyProfile()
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
    fs.rmSync(outDir, {recursive: true, force: true})
    fs.mkdirSync(path.join(outDir, 'files'), {recursive: true})

    const {chromium} = await import('@playwright/test')
    const browser = await chromium.launch({headless: !headed})
    const context = await browser.newContext({serviceWorkers: 'block', viewport: {width: 1440, height: 900}})
    const page = await context.newPage()
    const recorder = createRecorder()
    recorder.listen(page)
    await crawl(page)
    // The recording UI can skip polling when it already knows the server address.
    await page.evaluate(() => fetch('/api/ping').then(response => response.json()))
    const media = new Map()
    for (const entry of recorder.entries) {
      if (!/^\/api\/media\/items$/i.test(entry.url)) continue
      for (const item of entry.data?.items || []) media.set(item.id, item)
    }
    for (const item of media.values()) {
      if (item.ext === 'mp4' || item.ext === 'webm') recorder.videoIds.add(String(item.id))
      const urls = [`/api/Media/${item.id}`, `/api/Mark/video/${item.id}`]
      if (item.ext === 'mp4' || item.ext === 'webm') urls.push(`/api/VideoMetadata/${item.id}`)
      else urls.push(`/api/get-file?url=${encodeURIComponent(item.path)}`)
      await page.evaluate(async (urls) => {
        for (const url of urls) await fetch(url).then(response => response.arrayBuffer())
      }, urls)
    }
    await recorder.settle()
    await browser.close()
    await saveVideos(recorder)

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
