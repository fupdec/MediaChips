/**
 * Pure parser for scene-style file names, used to build better text queries and to
 * score candidates. It only extracts what is reasonably unambiguous (studio, release
 * date, title); performer names stay inside the title text on purpose.
 */

export interface ParsedSceneFilename {
  /** Studio / site guess, as written in the file name. */
  studio: string | null
  /** Release date as YYYY-MM-DD, or null. */
  date: string | null
  /** Title words without studio, date and quality tokens. */
  title: string
  /** Text query for a scene search: studio (if any) + title. */
  query: string
}

const QUALITY_TOKENS =
  /\b(?:2160p|1440p|1080p|720p|480p|4k|8k|uhd|fhd|hd|sd|x264|x265|h264|h265|hevc|avc|webrip|web[- ]?dl|bluray|bdrip|dvdrip|hdr|sdr|mp4|mkv)\b/gi

// 2023-05-14, 2023.05.14, 2023_05_14, 2023 05 14
const DATE_YMD = /(?<!\d)((?:19|20)\d{2})[-._ ](0[1-9]|1[0-2])[-._ ](0[1-9]|[12]\d|3[01])(?!\d)/
// 23.05.14 — release-group style, only with dot/dash/space separators and a studio before it
const DATE_YY = /(?<!\d)(\d{2})[-. ](0[1-9]|1[0-2])[-. ](0[1-9]|[12]\d|3[01])(?!\d)/

function clean(text: string): string {
  // Separators first: "_" is a word character, so "name_720p" has no \b before "720p".
  return text
    .replace(/[._]+/g, ' ')
    .replace(QUALITY_TOKENS, ' ')
    .replace(/[[\](){}]/g, ' ')
    .replace(/\s+-\s+|\s+-+|-+\s+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

function isRealDate(y: number, m: number, d: number): boolean {
  const dt = new Date(Date.UTC(y, m - 1, d))
  return dt.getUTCFullYear() === y && dt.getUTCMonth() === m - 1 && dt.getUTCDate() === d
}

function pad(n: number): string {
  return String(n).padStart(2, '0')
}

export function parseSceneFilename(filename: string): ParsedSceneFilename {
  const base = String(filename || '').replace(/\\/g, '/').split('/').pop() || ''
  const noExt = base.replace(/\.[a-z0-9]{2,4}$/i, '')

  let studio: string | null = null
  let rest = noExt

  // "[Studio] Title"
  const bracket = rest.match(/^\s*\[([^\]]{2,60})\]\s*(.*)$/)
  if (bracket) {
    studio = clean(bracket[1]) || null
    rest = bracket[2]
  }

  let date: string | null = null
  let before = ''
  let after = rest

  const ymd = rest.match(DATE_YMD)
  if (ymd && ymd.index != null) {
    const [y, m, d] = [Number(ymd[1]), Number(ymd[2]), Number(ymd[3])]
    if (isRealDate(y, m, d)) {
      date = `${y}-${pad(m)}-${pad(d)}`
      before = rest.slice(0, ymd.index)
      after = rest.slice(ymd.index + ymd[0].length)
    }
  }

  if (!date) {
    const yy = rest.match(DATE_YY)
    // Require something before the date, otherwise "12 05 03 ..." is too ambiguous.
    if (yy && yy.index != null && clean(rest.slice(0, yy.index)).length >= 2) {
      const [y, m, d] = [2000 + Number(yy[1]), Number(yy[2]), Number(yy[3])]
      if (isRealDate(y, m, d) && y <= new Date().getUTCFullYear() + 1) {
        date = `${y}-${pad(m)}-${pad(d)}`
        before = rest.slice(0, yy.index)
        after = rest.slice(yy.index + yy[0].length)
      }
    }
  }

  if (date && !studio) {
    const guess = clean(before)
    studio = guess || null
  }

  const title = clean(date ? after : rest)
  const query = [studio, title].filter(Boolean).join(' ').trim()

  return {studio, date, title, query}
}
