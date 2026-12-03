import axios from 'axios'
import type {OpenverseImage} from '../../shared/tagPhotos'
import {publicHttpsAgent} from './webVideo/network'
import {downloadRemoteThumbnail} from './remoteThumbnailDownload'
import {addTagPhoto, TagPhotoError} from './tagPhotos'
import type {ApiDb} from '../types/db'

const API = 'https://api.openverse.org/v1/images/'
const LICENSES = new Set(['cc0', 'pdm', 'by', 'by-sa'])
const UUID = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i

function webUrl(value: unknown): string | null {
  if (typeof value !== 'string') return null
  try {
    const url = new URL(value)
    return url.protocol === 'https:' && !url.username && !url.password ? url.href : null
  } catch { return null }
}

export function parseOpenverseImage(data: any): OpenverseImage | null {
  const sourceUrl = webUrl(data?.foreign_landing_url)
  const licenseUrl = webUrl(data?.license_url)
  const thumbnail = webUrl(data?.thumbnail)
  if (!UUID.test(data?.id) || !sourceUrl || !licenseUrl || !thumbnail || !LICENSES.has(data?.license)) return null
  return {
    id: data.id,
    title: String(data.title || '').slice(0, 500),
    thumbnail,
    attribution: {
      provider: 'openverse', identifier: data.id,
      creator: String(data.creator || '').slice(0, 1000), creatorUrl: webUrl(data.creator_url),
      sourceUrl, license: [data.license === 'pdm' ? 'Public Domain' : data.license === 'cc0' ? 'CC0' : `CC ${data.license.toUpperCase()}`, data.license_version].filter(Boolean).join(' '),
      licenseUrl, attribution: String(data.attribution || '').slice(0, 10000),
    },
  }
}

async function request(endpoint: string, params?: Record<string, string | number>) {
  const response = await axios.get(endpoint, {
    params, timeout: 15_000, maxContentLength: 2 * 1024 * 1024, maxRedirects: 0,
    httpsAgent: publicHttpsAgent, proxy: false,
    headers: {'User-Agent': 'MediaChips (https://github.com/fupdec/MediaChips)'},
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

export async function importOpenversePhoto(db: ApiDb, tagId: number, id: string) {
  if (!UUID.test(id)) throw new TagPhotoError('Invalid Openverse image id.')
  // Re-read the provider record: the client cannot substitute an arbitrary URL or license.
  const data = await request(`${API}${id}/`)
  const item = parseOpenverseImage(data)
  const url = webUrl(data.url)
  if (!item || item.id !== id || !url) throw new TagPhotoError('This image is not available for import.')
  const image = await downloadRemoteThumbnail(url)
  return addTagPhoto(db, tagId, {
    image: image.toString('base64'), source: 'url', attribution: item.attribution,
  })
}
