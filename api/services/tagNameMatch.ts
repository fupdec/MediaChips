import {transliterateToLatin} from '../../shared/transliterate'

/** Finds a name typed by ear: in another alphabet, with a typo or in a declined form. Pure logic, no database. */

export type NamedTag = {id: number; name: string; synonyms?: string | null}
export type NameMatch = {id: number; name: string; distance: number}

/** Spellings that sound alike get the same key: "велисити вон" and "Velicity Von" → "velisiti von". */
export function phoneticNameKey(text: string): string {
  return transliterateToLatin(String(text || '').normalize('NFC').toLowerCase())
    .normalize('NFD').replace(/\p{M}/gu, '')
    .replace(/[^\p{L}\p{N}]+/gu, ' ').trim()
    .replace(/ph/g, 'f')
    .replace(/ck/g, 'k')
    .replace(/c(?=[eiy])/g, 's')
    .replace(/c(?!h)/g, 'k')
    .replace(/kh/g, 'h')
    .replace(/q/g, 'k')
    .replace(/x/g, 'ks')
    .replace(/w/g, 'v')
    .replace(/[yj]/g, 'i')
    .replace(/(\p{L})\1+/gu, '$1')
}

/** Edit distance where swapped neighbours count once; anything above `max` is returned as `max + 1`. */
export function boundedEditDistance(a: string, b: string, max: number): number {
  if (a === b) return 0
  if (Math.abs(a.length - b.length) > max) return max + 1
  let beforePrevious: number[] = []
  let previous = Array.from({length: b.length + 1}, (_, index) => index)
  for (let i = 1; i <= a.length; i += 1) {
    const row = [i]
    let best = i
    for (let j = 1; j <= b.length; j += 1) {
      let value = Math.min(previous[j] + 1, row[j - 1] + 1, previous[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1))
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) value = Math.min(value, beforePrevious[j - 2] + 1)
      row.push(value)
      best = Math.min(best, value)
    }
    if (best > max) return max + 1
    beforePrevious = previous
    previous = row
  }
  return Math.min(previous[b.length], max + 1)
}

const allowedDistance = (key: string) => key.length < 6 ? 0 : key.length < 10 ? 1 : 2

function nameKeys(tag: NamedTag): string[] {
  return [...new Set([tag.name, ...String(tag.synonyms || '').split(/[,;\n]/)].map(phoneticNameKey).filter(Boolean))]
}

const closestFirst = (a: NameMatch, b: NameMatch) => a.distance - b.distance || a.name.localeCompare(b.name)

/** Tags whose name or synonym sounds like the whole query, closest first. */
export function matchTagsByName(tags: NamedTag[], query: string, limit = 5): NameMatch[] {
  const key = phoneticNameKey(query)
  if (!key) return []
  const max = allowedDistance(key)
  const matches: NameMatch[] = []
  for (const tag of tags) {
    const distance = Math.min(max + 1, ...nameKeys(tag).map((name) => boundedEditDistance(key, name, max)))
    if (distance <= max) matches.push({id: tag.id, name: tag.name, distance})
  }
  return matches.sort(closestFirst).slice(0, limit)
}
