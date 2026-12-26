import {DOMParser} from '@xmldom/xmldom'
import type {ComicDirection} from '../../shared/comics'

/** ComicInfo.xml is a small ComicRack document; anything bigger is not one. */
export const MAX_COMIC_INFO_BYTES = 1024 * 1024

export type ComicInfo = {
  title: string | null
  series: string | null
  number: string | null
  volume: string | null
  year: number | null
  publisher: string | null
  writer: string | null
  artist: string | null
  genre: string | null
  language: string | null
  summary: string | null
  direction: ComicDirection
  /** Page marked as the front cover, if the file marks one. */
  coverPage: number | null
}

const decode = (bytes: Uint8Array) => {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder('utf-16be').decode(bytes)
  return new TextDecoder('utf-8').decode(bytes)
}

/** Returns null for a file that is not a readable ComicInfo document: the comic itself is still fine. */
export function parseComicInfo(bytes: Uint8Array): ComicInfo | null {
  if (!bytes.length || bytes.length > MAX_COMIC_INFO_BYTES) return null
  const xml = decode(bytes).replace(/^\uFEFF/, '').trim()
  // No DTD is ever needed here, and refusing one rules out entity expansion.
  if (/<!DOCTYPE/i.test(xml)) return null

  let root
  try {
    root = new DOMParser({errorHandler: (level: string, message: string) => {
      if (level !== 'warning') throw new Error(message)
    }}).parseFromString(xml, 'text/xml').documentElement
  } catch {
    return null
  }
  if (!root || root.localName !== 'ComicInfo') return null

  const values = new Map<string, string>()
  let coverPage: number | null = null
  for (let node = root.firstChild; node; node = node.nextSibling) {
    if (node.nodeType !== 1) continue
    const element = node as unknown as typeof root
    const name = String(element.localName)
    if (name !== 'Pages') {
      values.set(name, String(element.textContent || '').trim())
      continue
    }
    for (const page of Array.from(element.getElementsByTagName('Page'))) {
      if (page.getAttribute('Type') !== 'FrontCover') continue
      const image = Number(page.getAttribute('Image'))
      if (coverPage === null && Number.isInteger(image) && image >= 0) coverPage = image
    }
  }

  const text = (name: string, max = 500) => values.get(name)?.slice(0, max) || null
  const year = Number(values.get('Year'))
  return {
    title: text('Title'),
    series: text('Series'),
    number: text('Number', 50),
    // -1 is how ComicRack writes "not set" for numbers.
    volume: values.get('Volume') === '-1' ? null : text('Volume', 50),
    year: Number.isInteger(year) && year > 0 && year < 10000 ? year : null,
    publisher: text('Publisher'),
    writer: text('Writer'),
    artist: text('Penciller') || text('Inker') || text('CoverArtist'),
    genre: text('Genre'),
    language: text('LanguageISO', 50),
    summary: text('Summary', 20_000),
    direction: values.get('Manga')?.toLowerCase() === 'yesandrighttoleft' ? 'rtl' : 'ltr',
    coverPage,
  }
}
