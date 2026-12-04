/**
 * Tags, ratings, favorites and markers for the website demo (scripts/demo-library-seed.json), applied to the
 * recorder's temporary copy through the running server's own API, so it works on any schema version and
 * the prepared library is never changed. Entries are keyed by file name without extension; files the
 * library does not hold are skipped, so the seed can list more samples than a library has.
 */
import fs from 'node:fs'
import path from 'node:path'

export function fileStem(filePath) {
  const base = path.basename(String(filePath || '').replace(/\\/g, '/'))
  const dot = base.lastIndexOf('.')
  return dot > 0 ? base.slice(0, dot) : base
}

/** The library media type whose extensions cover the file (videos, images, ...), or null. */
export function mediaTypeForFile(mediaTypes, filePath) {
  const ext = path.extname(String(filePath)).slice(1).toLowerCase()
  if (!ext) return null
  return mediaTypes.find(type => String(type.extensions || '').toLowerCase().split(',').map(item => item.trim()).includes(ext)) || null
}

/** Files of `roots` (recursive, hidden files skipped) that the library does not hold yet. */
export function listImportFiles(roots, knownPaths) {
  const known = new Set(knownPaths)
  const files = []
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, {withFileTypes: true})) {
      if (entry.name.startsWith('.')) continue
      const full = path.join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else if (entry.isFile() && !known.has(full)) files.push(full)
    }
  }
  for (const root of roots) if (fs.existsSync(root)) walk(root)
  return files.sort()
}

export function readDemoSeed(file) {
  const seed = JSON.parse(fs.readFileSync(file, 'utf8'))
  if (seed?.version !== 1 || typeof seed.media !== 'object' || typeof seed.tags !== 'object') {
    throw new Error(`${file} is not a demo seed (version 1 with tags and media)`)
  }
  return seed
}

/**
 * @param {{tags: Record<string, string>, media: Record<string, {tags?: string[], rating?: number,
 *   favorite?: boolean, marks?: {at: number, tag: string}[]}>}} seed
 * @param {{id: number, path: string, duration?: number | null, mediaTypeId?: number}[]} mediaRows
 */
export function planDemoSeed(seed, mediaRows) {
  const items = []
  const tagNames = new Set()
  const mediaTypeIds = new Set()
  for (const row of mediaRows) {
    const entry = seed.media[fileStem(row.path)]
    if (!entry) continue
    const duration = Number(row.duration) || 0
    const marks = duration > 0
      ? (entry.marks || [])
        .filter(mark => mark.at > 0 && mark.at < 1)
        .map(mark => ({time: Math.round(duration * mark.at * 10) / 10, tag: mark.tag}))
      : []
    const tags = [...new Set([...(entry.tags || []), ...marks.map(mark => mark.tag)])]
    for (const name of tags) tagNames.add(name)
    if (Number(row.mediaTypeId) > 0) mediaTypeIds.add(Number(row.mediaTypeId))
    items.push({
      mediaId: Number(row.id),
      tags,
      update: {
        ...(entry.rating ? {rating: entry.rating} : {}),
        ...(entry.favorite ? {favorite: true} : {}),
      },
      marks,
    })
  }
  const unknown = [...tagNames].filter(name => !(name in seed.tags))
  if (unknown.length) throw new Error(`Demo seed uses tags missing from its "tags" list: ${unknown.join(', ')}`)
  return {
    tags: [...tagNames].map(name => ({name, color: seed.tags[name]})),
    items,
    mediaTypeIds: [...mediaTypeIds],
  }
}

async function call(baseUrl, method, url, body) {
  const response = await fetch(`${baseUrl}${url}`, {
    method,
    headers: {'content-type': 'application/json'},
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const text = await response.text()
  if (!response.ok) throw new Error(`${method} ${url}: HTTP ${response.status} ${text.slice(0, 200)}`)
  if (!text) return null
  try {
    return JSON.parse(text)
  } catch {
    // Some task routes answer with plain text ("success").
    return text
  }
}

/** Same starter category the app creates for an empty library (src/services/ensureStarterMeta.ts). */
const STARTER_TAGS = {type: 'array', name: 'Tags', icon: 'tag-multiple-outline', parser: true, pageSetting: {page: 1}}

/** The library's Tags category, created and shown for the seeded media types when the library has none. */
async function ensureTagCategory(baseUrl, mediaTypeIds) {
  const metas = await call(baseUrl, 'GET', '/api/Meta')
  const arrays = (Array.isArray(metas) ? metas : []).filter(meta => meta.type === 'array')
  let meta = arrays.find(item => Boolean(item.parser)) || arrays.find(item => String(item.name).trim().toLowerCase() === 'tags')
  if (!meta) meta = await call(baseUrl, 'POST', '/api/Meta', {...STARTER_TAGS, hint: 'Tags'})
  for (const mediaTypeId of mediaTypeIds) {
    const assigned = await call(baseUrl, 'GET', `/api/MetaInMediaType?mediaTypeId=${mediaTypeId}`)
    const rows = Array.isArray(assigned) ? assigned : []
    if (rows.some(row => Number(row.metaId) === Number(meta.id))) continue
    await call(baseUrl, 'POST', '/api/MetaInMediaType', {metaId: meta.id, mediaTypeId, order: rows.length})
  }
  return Number(meta.id)
}

/** @returns {Promise<{tags: number, media: number, marks: number}>} */
export async function applyDemoSeed(baseUrl, plan) {
  const metaId = await ensureTagCategory(baseUrl, plan.mediaTypeIds)
  const byName = new Map()
  const existing = await call(baseUrl, 'GET', '/api/Tag')
  for (const tag of Array.isArray(existing) ? existing : []) byName.set(String(tag.name).toLowerCase(), tag)

  const missing = plan.tags.filter(tag => !byName.has(tag.name.toLowerCase()))
  if (missing.length) {
    const created = await call(baseUrl, 'POST', '/api/Tag', missing.map(tag => ({...tag, metaId})))
    for (const tag of Array.isArray(created) ? created : []) byName.set(String(tag.name).toLowerCase(), tag)
  }
  const tagFor = (name) => {
    const tag = byName.get(name.toLowerCase())
    if (!tag?.id || !tag.metaId) throw new Error(`Demo seed: tag "${name}" was not created`)
    return tag
  }

  const links = plan.items.flatMap(item => item.tags.map((name) => {
    const tag = tagFor(name)
    return {mediaId: item.mediaId, tagId: tag.id, metaId: tag.metaId}
  }))
  if (links.length) await call(baseUrl, 'POST', '/api/TagsInMedia', links)

  let marks = 0
  for (const item of plan.items) {
    if (Object.keys(item.update).length) await call(baseUrl, 'PUT', `/api/Media/${item.mediaId}`, item.update)
    for (const mark of item.marks) {
      const created = await call(baseUrl, 'POST', '/api/Mark', {
        type: 'meta', time: mark.time, end: null, tagId: tagFor(mark.tag).id, mediaId: item.mediaId, text: null,
      })
      marks += 1
      if (!created?.id) continue
      // A marker without its frame shows a blank tile on the Markers page.
      await call(baseUrl, 'POST', '/api/Task/createMarkThumbForMark', {markId: created.id, mediaId: item.mediaId, overwrite: true})
        .catch(error => console.warn(`[record] marker thumb ${created.id}: ${error.message}`))
    }
  }
  return {tags: plan.tags.length, media: plan.items.length, marks}
}
