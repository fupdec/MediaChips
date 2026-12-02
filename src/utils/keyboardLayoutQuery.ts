/**
 * Fallback queries for text typed with the wrong keyboard layout or input mode, for every UI locale:
 * Russian/Ukrainian ЙЦУКЕН ("ыац" -> "sfw"), Korean 2-set ("ㄴㄹㅈ" -> "sfw", "tjfwjd" -> "설정"),
 * Japanese kana/romaji ("せっちんgs" -> "settings", "firuta-" -> "フィルター"), Zhuyin, German QWERTZ,
 * French AZERTY, Turkish Q and the letter keys of Spanish/Italian/Portuguese layouts, full-width input, and a
 * Latin spelling of Cyrillic ("сфв" -> "sfw"). Search UIs try these only when the original query finds nothing.
 */

type Layout = {
  locales: string[]
  /** Both sides are Latin script: plain English words also convert, so try it late unless it is the UI locale's. */
  latin?: boolean
  /** Text typed in this layout while English keys were meant. */
  toEn: (text: string) => string[]
  /** Text typed on an English layout while this layout was meant. */
  fromEn: (text: string) => string[]
}

const LETTER = /\p{L}/u
const ASCII = /^[\x20-\x7e]$/

function mapChars(text: string, map: Map<string, string>): string {
  let out = ''
  for (const char of text) out += map.get(char) ?? char
  return out
}

/** Layout given as the characters produced by the same physical keys as `enKeys` on US QWERTY. */
function keyPairLayout(locales: string[], enKeys: string, localKeys: string, opts: {latin?: boolean; extraToEn?: Record<string, string>} = {}): Layout {
  const en = Array.from(enKeys)
  const local = Array.from(localKeys)
  if (en.length !== local.length) throw new Error(`Keyboard layout ${locales.join(',')} is misaligned`)
  const toEnMap = new Map<string, string>()
  const fromEnMap = new Map<string, string>()
  for (let i = 0; i < en.length; i++) {
    const enKey = en[i]!
    const localKey = local[i]!
    // Only rewrite into or out of letters; an ASCII letter becoming punctuation ("m" -> ";") is never what was meant.
    if (LETTER.test(localKey)) fromEnMap.set(enKey, localKey)
    if (!(ASCII.test(localKey) && !LETTER.test(enKey))) toEnMap.set(localKey, enKey)
  }
  for (const [localKey, enKey] of Object.entries(opts.extraToEn ?? {})) toEnMap.set(localKey, enKey)
  return {
    locales,
    latin: opts.latin,
    toEn: (text) => [mapChars(text, toEnMap)],
    fromEn: (text) => [mapChars(text, fromEnMap)],
  }
}

const RUSSIAN = keyPairLayout(
  ['ru'],
  '`qwertyuiop[]asdfghjkl;\'zxcvbnm,./~QWERTYUIOP{}ASDFGHJKL:"ZXCVBNM<>?',
  'ёйцукенгшщзхъфывапролджэячсмитьбю.ЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,',
  // Ukrainian keys at the same positions.
  {extraToEn: {і: 's', І: 'S', ї: ']', Ї: '}', є: '\'', Є: '"', ґ: '`', Ґ: '~'}},
)

const GERMAN = keyPairLayout(['de'], 'yzYZ;\'[:"{', 'zyZYöäüÖÄÜ', {latin: true})
const FRENCH = keyPairLayout(['fr'], 'qwazQWAZ;:m,', 'azqwAZQWmM,;', {latin: true})
const TURKISH = keyPairLayout(['tr'], '[];\',.i{}:"<>I', 'ğüşiöçıĞÜŞİÖÇI', {latin: true})
const SPANISH = keyPairLayout(['es'], ';:', 'ñÑ', {latin: true})
const ITALIAN = keyPairLayout(['it'], ';\'[\\', 'òàèù', {latin: true})
const PORTUGUESE = keyPairLayout(['pt'], ';:', 'çÇ', {latin: true})

// Zhuyin (Dachen) symbols typed without the IME composing them. Only the direction to English makes sense.
const ZHUYIN_MAP = new Map<string, string>()
{
  const keys = '1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-3467'
  const symbols = 'ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˇˋˊ˙'
  const k = Array.from(keys)
  Array.from(symbols).forEach((symbol, i) => ZHUYIN_MAP.set(symbol, k[i]!))
}
const ZHUYIN: Layout = {
  locales: ['tw'],
  toEn: (text) => [mapChars(text, ZHUYIN_MAP)],
  fromEn: () => [],
}

// ---- Korean (Dubeolsik) ----

const HANGUL_KEYS = 'qwertasdfgzxcvyuiophjklbnmQWERTOP'
const HANGUL_JAMO = 'ㅂㅈㄷㄱㅅㅁㄴㅇㄹㅎㅋㅌㅊㅍㅛㅕㅑㅐㅔㅗㅓㅏㅣㅠㅜㅡㅃㅉㄸㄲㅆㅒㅖ'
const JAMO_TO_KEY = new Map<string, string>()
const KEY_TO_JAMO = new Map<string, string>()
for (let i = 0; i < HANGUL_KEYS.length; i++) {
  JAMO_TO_KEY.set(HANGUL_JAMO[i]!, HANGUL_KEYS[i]!)
  KEY_TO_JAMO.set(HANGUL_KEYS[i]!, HANGUL_JAMO[i]!)
}
const CHO = Array.from('ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ')
const JUNG = Array.from('ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ')
const JONG = ['', ...Array.from('ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ')]
const COMPOUND: Record<string, string> = {
  ㅘ: 'ㅗㅏ', ㅙ: 'ㅗㅐ', ㅚ: 'ㅗㅣ', ㅝ: 'ㅜㅓ', ㅞ: 'ㅜㅔ', ㅟ: 'ㅜㅣ', ㅢ: 'ㅡㅣ',
  ㄳ: 'ㄱㅅ', ㄵ: 'ㄴㅈ', ㄶ: 'ㄴㅎ', ㄺ: 'ㄹㄱ', ㄻ: 'ㄹㅁ', ㄼ: 'ㄹㅂ', ㄽ: 'ㄹㅅ', ㄾ: 'ㄹㅌ', ㄿ: 'ㄹㅍ', ㅀ: 'ㄹㅎ', ㅄ: 'ㅂㅅ',
}
const COMBINE = new Map(Object.entries(COMPOUND).map(([whole, parts]) => [parts, whole]))
const isVowel = (jamo: string | undefined) => Boolean(jamo && JUNG.includes(jamo))

function hangulToKeys(text: string): string {
  let out = ''
  const jamoKeys = (jamo: string) => Array.from(COMPOUND[jamo] ?? jamo).map((j) => JAMO_TO_KEY.get(j) ?? j).join('')
  for (const char of text) {
    const code = char.codePointAt(0)!
    if (code >= 0xac00 && code <= 0xd7a3) {
      const index = code - 0xac00
      out += jamoKeys(CHO[Math.floor(index / 588)]!) + jamoKeys(JUNG[Math.floor((index % 588) / 28)]!) + jamoKeys(JONG[index % 28]!)
    } else if (COMPOUND[char] || JAMO_TO_KEY.has(char)) {
      out += jamoKeys(char)
    } else {
      out += char
    }
  }
  return out
}

function keysToHangul(text: string): string {
  const jamos = Array.from(text).map((char) => KEY_TO_JAMO.get(char) ?? KEY_TO_JAMO.get(char.toLowerCase()) ?? char)
  let out = ''
  let cho = ''
  let jung = ''
  let jong = ''
  const flush = () => {
    if (cho && jung) {
      out += String.fromCharCode(0xac00 + (CHO.indexOf(cho) * 21 + JUNG.indexOf(jung)) * 28 + JONG.indexOf(jong))
    } else {
      out += cho + jung
    }
    cho = jung = jong = ''
  }
  for (let i = 0; i < jamos.length; i++) {
    const jamo = jamos[i]!
    if (isVowel(jamo)) {
      const combined = COMBINE.get(jung + jamo)
      if (cho && !jung) jung = jamo
      else if (jung && !jong && combined) jung = combined
      else { flush(); jung = jamo; flush() }
    } else if (CHO.includes(jamo) || JONG.includes(jamo)) {
      // A consonant before a vowel opens the next syllable; otherwise it closes the current one.
      if (isVowel(jamos[i + 1]) && CHO.includes(jamo)) { flush(); cho = jamo; continue }
      const combined = COMBINE.get(jong + jamo)
      if (cho && jung && !jong && JONG.includes(jamo)) jong = jamo
      else if (jong && combined) jong = combined
      else { flush(); cho = jamo }
    } else {
      flush()
      out += jamo
    }
  }
  flush()
  return out
}

const KOREAN: Layout = {
  locales: ['ko'],
  toEn: (text) => [hangulToKeys(text)],
  fromEn: (text) => [keysToHangul(text)],
}

// ---- Japanese (romaji input) ----

const ROMAJI_TO_KANA = new Map<string, string>()
{
  const rows: Record<string, string> = {
    '': 'あいうえお', k: 'かきくけこ', g: 'がぎぐげご', s: 'さしすせそ', z: 'ざじずぜぞ', t: 'たちつてと',
    d: 'だぢづでど', n: 'なにぬねの', h: 'はひふへほ', b: 'ばびぶべぼ', p: 'ぱぴぷぺぽ', m: 'まみむめも', r: 'らりるれろ',
  }
  for (const [consonant, kana] of Object.entries(rows)) {
    Array.from(kana).forEach((char, i) => ROMAJI_TO_KANA.set(consonant + 'aiueo'[i], char))
  }
  const yoon: Record<string, string> = {k: 'き', g: 'ぎ', s: 'し', z: 'じ', t: 'ち', d: 'ぢ', n: 'に', h: 'ひ', b: 'び', p: 'ぴ', m: 'み', r: 'り'}
  for (const [consonant, base] of Object.entries(yoon)) {
    ROMAJI_TO_KANA.set(`${consonant}ya`, `${base}ゃ`)
    ROMAJI_TO_KANA.set(`${consonant}yu`, `${base}ゅ`)
    ROMAJI_TO_KANA.set(`${consonant}yo`, `${base}ょ`)
  }
  // Insertion order matters for the reverse table: the first spelling is the "wapuro" one, the last the Hepburn one.
  const extra: Record<string, string> = {
    ya: 'や', yu: 'ゆ', yo: 'よ', wa: 'わ', wo: 'を', nn: 'ん',
    xa: 'ぁ', xi: 'ぃ', xu: 'ぅ', xe: 'ぇ', xo: 'ぉ', xtu: 'っ', xya: 'ゃ', xyu: 'ゅ', xyo: 'ょ',
    shi: 'し', chi: 'ち', tsu: 'つ', fu: 'ふ', ji: 'じ',
    sha: 'しゃ', shu: 'しゅ', sho: 'しょ', cha: 'ちゃ', chu: 'ちゅ', cho: 'ちょ', ja: 'じゃ', ju: 'じゅ', jo: 'じょ',
    fa: 'ふぁ', fi: 'ふぃ', fe: 'ふぇ', fo: 'ふぉ', thi: 'てぃ', dhi: 'でぃ', wi: 'うぃ', we: 'うぇ', ye: 'いぇ',
    she: 'しぇ', che: 'ちぇ', je: 'じぇ', vu: 'ゔ', va: 'ゔぁ', vi: 'ゔぃ', ve: 'ゔぇ', vo: 'ゔぉ',
  }
  for (const [romaji, kana] of Object.entries(extra)) ROMAJI_TO_KANA.set(romaji, kana)
}

const KANA_WAPURO = new Map<string, string>()
const KANA_HEPBURN = new Map<string, string>()
for (const [romaji, kana] of ROMAJI_TO_KANA) {
  if (!KANA_WAPURO.has(kana)) KANA_WAPURO.set(kana, romaji)
  KANA_HEPBURN.set(kana, romaji)
}
KANA_WAPURO.set('ん', 'n')
KANA_HEPBURN.set('ん', 'n')

const toHiragana = (text: string) => text.replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60))
const toKatakana = (text: string) => text.replace(/[ぁ-ゖ]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0x60))
const KANA = /[ぁ-ゖァ-ヺー]/

function romajiToHiragana(text: string): string {
  const s = text.toLowerCase()
  let out = ''
  let i = 0
  while (i < s.length) {
    const c = s[i]!
    const next = s[i + 1]
    if (c === '-') { out += 'ー'; i++; continue }
    if (/[bcdfghjkmpqrstvwxyz]/.test(c) && next === c) { out += 'っ'; i++; continue }
    let matched = false
    for (let length = 3; length >= 1; length--) {
      const kana = ROMAJI_TO_KANA.get(s.slice(i, i + length))
      if (kana) { out += kana; i += length; matched = true; break }
    }
    if (matched) continue
    out += c === 'n' && !/[aiueoy]/.test(next ?? '') ? 'ん' : text[i]!
    i++
  }
  return out
}

function kanaToRomaji(text: string, table: Map<string, string>): string {
  const s = toHiragana(text)
  let out = ''
  let doubleNext = false
  let i = 0
  while (i < s.length) {
    const c = s[i]!
    if (c === 'ー') { out += '-'; i++; continue }
    if (c === 'っ') { doubleNext = true; i++; continue }
    const pair = table.get(s.slice(i, i + 2))
    const romaji = pair ?? table.get(c) ?? c
    i += pair ? 2 : 1
    out += doubleNext && /^[a-z]/.test(romaji) ? romaji[0] + romaji : romaji
    doubleNext = false
  }
  return out
}

const JAPANESE: Layout = {
  locales: ['ja'],
  toEn: (text) => KANA.test(text) ? [kanaToRomaji(text, KANA_WAPURO), kanaToRomaji(text, KANA_HEPBURN)] : [],
  fromEn: (text) => {
    if (!/[a-z]/i.test(text)) return []
    const hiragana = romajiToHiragana(text)
    return [toKatakana(hiragana), hiragana]
  },
}

const LAYOUTS: Layout[] = [RUSSIAN, KOREAN, JAPANESE, ZHUYIN, GERMAN, FRENCH, TURKISH, SPANISH, ITALIAN, PORTUGUESE]

// ---- Cyrillic transliteration ----

// Phonetic spellings; the first option is the primary one, the others cover common ambiguity (в = v/w, к = k/c, …).
const TRANSLIT: Record<string, string[]> = {
  а: ['a'], б: ['b'], в: ['v', 'w'], г: ['g'], д: ['d'], е: ['e'], ё: ['e', 'yo'], ж: ['zh', 'j'],
  з: ['z'], и: ['i'], й: ['y', 'j', 'i'], к: ['k', 'c'], л: ['l'], м: ['m'], н: ['n'], о: ['o'],
  п: ['p'], р: ['r'], с: ['s', 'c'], т: ['t'], у: ['u'], ф: ['f'], х: ['h', 'kh'], ц: ['c', 'ts'],
  ч: ['ch'], ш: ['sh'], щ: ['sch', 'shch'], ъ: [''], ы: ['y', 'i'], ь: [''], э: ['e'], ю: ['yu', 'u'],
  я: ['ya', 'a'], і: ['i'], ї: ['yi', 'i'], є: ['ye', 'e'], ґ: ['g'],
}

const CYRILLIC = /[а-яёіїєґ]/i
const MAX_TRANSLIT_VARIANTS = 8

/** Latin spellings of Cyrillic text, primary first. Returns [] when the text has no Cyrillic letters. */
export function transliterateCyrillic(text: string, maxVariants = MAX_TRANSLIT_VARIANTS): string[] {
  if (!CYRILLIC.test(text)) return []
  let variants = ['']
  for (const char of text.toLowerCase()) {
    const options = TRANSLIT[char] ?? [char]
    const next: string[] = []
    // Breadth-first so the primary spelling of every letter stays first and the cap drops only exotic combinations.
    for (const option of options) {
      for (const prefix of variants) {
        if (next.length >= maxVariants) break
        next.push(prefix + option)
      }
    }
    variants = next
  }
  return [...new Set(variants)]
}

/** Retype Russian-layout text as English or the other way round, picking the direction from the letters present. */
export function switchKeyboardLayout(text: string): string {
  const hasCyrillic = CYRILLIC.test(text)
  if (hasCyrillic === /[a-z]/i.test(text)) return text
  return (hasCyrillic ? RUSSIAN.toEn(text) : RUSSIAN.fromEn(text))[0]!
}

const MAX_ALTERNATIVES = 16

/** Full-width Latin/digits from CJK input modes ("ｓｆｗ") as plain ASCII. NFKC would also break Hangul jamo. */
const toHalfWidth = (text: string) =>
  text.replace(/[\uff01-\uff5e]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0)).replace(/\u3000/g, ' ')

/**
 * Alternative queries to try, most likely first, without the original. Conversions of non-Latin input come first
 * (they are a strong signal), then those of the UI locale's layout, then the remaining layouts.
 */
export function keyboardLayoutAlternatives(query: string, locale?: string | null): string[] {
  const trimmed = query.trim()
  if (!trimmed) return []
  const base = toHalfWidth(trimmed)
  const seen = new Set([trimmed.toLowerCase()])
  const out: string[] = []
  const add = (candidate: string) => {
    const value = candidate.trim()
    if (!value || seen.has(value.toLowerCase())) return
    seen.add(value.toLowerCase())
    out.push(value)
  }
  const isLocal = (layout: Layout) => Boolean(locale && layout.locales.includes(locale))
  const ordered = [...LAYOUTS.filter(isLocal), ...LAYOUTS.filter((layout) => !isLocal(layout))]

  add(base)
  for (const layout of ordered) if (!layout.latin) layout.toEn(base).forEach(add)
  transliterateCyrillic(base).forEach(add)
  for (const local of [true, false]) {
    for (const layout of ordered) {
      if (isLocal(layout) !== local) continue
      if (layout.latin) layout.toEn(base).forEach(add)
      layout.fromEn(base).forEach(add)
    }
  }
  return out.slice(0, MAX_ALTERNATIVES)
}

export type LayoutFallbackMatch<T> = {
  /** The query that produced `results`. */
  query: string
  results: T[]
  /** True when the results come from an alternative, not the typed query. */
  corrected: boolean
}

/**
 * Run `match` for the query and, only if it finds nothing (and `enabled`), for each layout/translit alternative.
 * Returns the query that produced the results so callers can highlight with it and tell the user.
 */
export function matchWithLayoutFallback<T>(
  query: string,
  match: (query: string) => T[],
  opts: {locale?: string | null; enabled?: boolean} = {},
): LayoutFallbackMatch<T> {
  const results = match(query)
  if (results.length || !query.trim() || opts.enabled === false) return {query, results, corrected: false}
  for (const alternative of keyboardLayoutAlternatives(query, opts.locale)) {
    const altResults = match(alternative)
    if (altResults.length) return {query: alternative, results: altResults, corrected: true}
  }
  return {query, results, corrected: false}
}

/** The option is on unless explicitly turned off ('0'), so libraries without the row get the correction. */
export function isLayoutCorrectionEnabled(value: unknown): boolean {
  return String(value ?? '1') !== '0'
}
