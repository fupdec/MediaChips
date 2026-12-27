import axios from 'axios'
import {isPublicWebHostname} from '../../shared/webVideo'
import {publicHttpAgent, publicHttpsAgent} from './webVideo/network'

const DEFAULT_TIMEOUT_MS = 30_000
const MAX_REDIRECTS = 5
const MAX_IMAGE_BYTES = 40 * 1024 * 1024
const DEFAULT_RETRIES = 3
const MIN_IMAGE_BYTES = 128

function sleep(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function isAcceptableImageContentType(contentType: string): boolean {
  if (!contentType) return true
  return contentType.startsWith('image/') || contentType.includes('octet-stream')
}

function looksLikeImage(buffer: Buffer): boolean {
  if (buffer.length < 12) return false
  if (buffer[0] === 0xff && buffer[1] === 0xd8) return true
  if (buffer[0] === 0x89 && buffer[1] === 0x50 && buffer[2] === 0x4e && buffer[3] === 0x47) return true
  if (buffer[0] === 0x47 && buffer[1] === 0x49 && buffer[2] === 0x46) return true
  if (buffer.toString('ascii', 0, 4) === 'RIFF' && buffer.toString('ascii', 8, 12) === 'WEBP') return true
  if (buffer.toString('ascii', 4, 8) === 'ftyp') return true
  return false
}

function buildDownloadHeaders(url: string, referer?: string) {
  return {
    'User-Agent':
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36',
    Accept: 'image/*,*/*;q=0.8',
    ...(referer ? {Referer: referer} : {}),
  }
}

function refererCandidatesForUrl(url: URL): Array<string | undefined> {
  // TMDB CDN is more reliable without a referer (and rejects image.tmdb.org as referer).
  if (/(^|\.)tmdb\.org$/i.test(url.hostname)) {
    return [undefined, 'https://www.themoviedb.org/']
  }
  // TPDB CDN accepts either the site or CDN origin; prefer the site first.
  if (/(^|\.)theporndb\.net$/i.test(url.hostname)) {
    return ['https://theporndb.net/', `${url.origin}/`, undefined]
  }
  return [`${url.origin}/`, undefined]
}

/**
 * The URL comes from API callers (tag photos, posters from scrapers), so it must
 * not reach this machine or its network: only public DNS names, checked again at
 * connect time (publicLookup) and on every redirect hop. IP literals and env
 * proxies are refused because both skip the DNS check.
 */
export function parsePublicImageUrl(raw: string): URL {
  let url: URL
  try {
    url = new URL(raw.trim())
  } catch {
    throw new Error('Invalid image URL')
  }
  if (url.protocol !== 'https:' || url.username || url.password) {
    throw new Error('Invalid image URL')
  }
  if (!isPublicWebHostname(url.hostname)) {
    throw new Error('Image URL must point to a public web address')
  }
  return url
}

async function fetchImageOnce(start: URL, timeoutMs: number, referer: string | undefined) {
  let url = start
  for (let hop = 0; hop <= MAX_REDIRECTS; hop++) {
    const response = await axios.get(url.href, {
      responseType: 'arraybuffer',
      timeout: timeoutMs,
      maxRedirects: 0,
      maxContentLength: MAX_IMAGE_BYTES,
      proxy: false,
      httpAgent: publicHttpAgent,
      httpsAgent: publicHttpsAgent,
      headers: buildDownloadHeaders(url.href, referer),
      validateStatus: (status) => status >= 200 && status < 400,
    })
    if (response.status < 300) return response
    const location = response.headers?.location
    if (!location) throw new Error(`Image redirect without location (${response.status})`)
    url = parsePublicImageUrl(new URL(String(location), url).href)
  }
  throw new Error('Too many image redirects')
}

export async function downloadRemoteImage(
  url: string,
  {retries = DEFAULT_RETRIES, timeoutMs = DEFAULT_TIMEOUT_MS} = {},
): Promise<Buffer> {
  const parsedUrl = parsePublicImageUrl(url)
  const refererCandidates = refererCandidatesForUrl(parsedUrl)

  let lastError: unknown

  for (let attempt = 1; attempt <= retries; attempt++) {
    for (const referer of refererCandidates) {
      try {
        const response = await fetchImageOnce(parsedUrl, timeoutMs, referer)

        const contentType = String(response.headers['content-type'] || '').toLowerCase()
        if (!isAcceptableImageContentType(contentType)) {
          throw new Error(`Unexpected content type: ${contentType}`)
        }

        const buffer = Buffer.from(response.data)
        if (buffer.length < MIN_IMAGE_BYTES) {
          throw new Error(`Downloaded image is too small (${buffer.length} bytes)`)
        }
        if (!looksLikeImage(buffer)) {
          throw new Error('Downloaded file is not an image')
        }

        return buffer
      } catch (error) {
        lastError = error
      }
    }

    if (attempt < retries) {
      await sleep(400 * attempt)
    }
  }

  if (lastError instanceof Error) throw lastError
  throw new Error('Failed to download image')
}
