import axios from 'axios'
import type {OpenverseImage} from '../../shared/tagPhotos'
import {publicHttpsAgent} from './webVideo/network'
import {downloadRemoteThumbnail} from './remoteThumbnailDownload'
import {addTagPhoto, TagPhotoError} from './tagPhotos'
import type {ApiDb} from '../types/db'

const API = 'https://api.openverse.org/v1/images/'
const LICENSES = new Set(['cc0', 'pdm', 'by', 'by-sa'])
const UUID = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i
// Wikimedia refuses requests without a descriptive User-Agent (HTTP 403).
const HEADERS = {'User-Agent': 'MediaChips (https://github.com/fupdec/MediaChips)'}
const WIKIMEDIA_FILE = /^https:\/\/upload\.wikimedia\.org\/wikipedia\/([a-z-]+)\/([0-9a-f])\/([0-9a-f]{2})\/([^/?#]+\.(?:jpe?g|png|gif|webp))$/i
/** Wikimedia serves thumbnails only in fixed widths; 500 px is one of them. */
const WIKIMEDIA_THUMB_WIDTH = 500

function webUrl(value: unknown): string | null {
  if (typeof value !== 'string') return null
  try {
    const url = new URL(value)
    return url.protocol === 'https:' && !url.username && !url.password ? url.href : null
  } catch { return null }
}

/** Some titles and credits come with HTML from the source page (`<div class='fn'>…`). */
export function plainText(value: unknown, max: number): string {
  return String(value ?? '')
    .replace(/<[^>]*>/g, ' ')
    .replace(/&nbsp;/g, ' ')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#0?39;/g, "'")
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, max)
}

/** A small preview straight from Wikimedia, for when Openverse cannot fetch it (HTTP 424). */
export function wikimediaThumbnail(url: string | null): string | null {
  const match = url ? WIKIMEDIA_FILE.exec(url) : null
  if (!match) return null
  const [, project, a, ab, file] = match
  return `https://upload.wikimedia.org/wikipedia/${project}/thumb/${a}/${ab}/${file}/${WIKIMEDIA_THUMB_WIDTH}px-${file}`
}

export function parseOpenverseImage(data: any): OpenverseImage | null {
  const sourceUrl = webUrl(data?.foreign_landing_url)
  const licenseUrl = webUrl(data?.license_url)
  const thumbnail = webUrl(data?.thumbnail)
  if (!UUID.test(data?.id) || !sourceUrl || !licenseUrl || !thumbnail || !LICENSES.has(data?.license)) return null
  return {
    id: data.id,
    title: plainText(data.title, 500),
    thumbnail,
    fallbackThumbnail: wikimediaThumbnail(webUrl(data.url)),
    attribution: {
      provider: 'openverse', identifier: data.id,
      creator: plainText(data.creator, 1000), creatorUrl: webUrl(data.creator_url),
      sourceUrl, license: [data.license === 'pdm' ? 'Public Domain' : data.license === 'cc0' ? 'CC0' : `CC ${data.license.toUpperCase()}`, data.license_version].filter(Boolean).join(' '),
      licenseUrl, attribution: String(data.attribution || '').slice(0, 10000),
    },
  }
}

async function request(endpoint: string, params?: Record<string, string | number>) {
  const response = await axios.get(endpoint, {
    params, timeout: 15_000, maxContentLength: 2 * 1024 * 1024, maxRedirects: 0,
    httpsAgent: publicHttpsAgent, proxy: false,
    headers: HEADERS,
  })
  return response.data
}

export async function searchOpenverse(query: string, page: number) {
  const data = await request(API, {q: query, page, page_size: 20, license: 'cc0,pdm,by,by-sa', mature: 'false'})
  return {
    results: (Array.isArray(data.results) ? data.results : []).map(parseOpenverseImage).filter((item: OpenverseImage | null): item is OpenverseImage => item !== null),
    hasNext: page < Math.min(Number(data.page_count) || 1, 20),
  }
}

/**
 * The original, or the Openverse preview when the source no longer serves it (Flickr answers
 * 403/502 for photos that were removed or restricted, while Openverse still has its cached copy).
 */
async function downloadImage(url: string, thumbnail: string): Promise<Buffer> {
  try {
    return await downloadRemoteThumbnail(url, undefined, HEADERS)
  } catch {
    try {
      return await downloadRemoteThumbnail(thumbnail, undefined, HEADERS)
    } catch {
      throw new TagPhotoError('This image is no longer available at its source.', 502)
    }
  }
}

export async function importOpenversePhoto(db: ApiDb, tagId: number, id: string) {
  if (!UUID.test(id)) throw new TagPhotoError('Invalid Openverse image id.')
  // Re-read the provider record: the client cannot substitute an arbitrary URL or license.
  const data = await request(`${API}${id}/`)
  const item = parseOpenverseImage(data)
  const url = webUrl(data.url)
  if (!item || item.id !== id || !url) throw new TagPhotoError('This image is not available for import.')
  const image = await downloadImage(url, item.thumbnail)
  return addTagPhoto(db, tagId, {
    image: image.toString('base64'), source: 'url', attribution: item.attribution,
  })
}
