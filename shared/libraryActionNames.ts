/** File and folder names built from card data. Pure: the server checks the disk, the UI could preview the same way. */

export type NameCard = {
  id: number
  /** File name without the extension. */
  stem: string
  folder: string
  rating: number
  date?: string | null
  width?: number | null
  height?: number | null
  /** Tag names by lower-case category name. */
  tags: Map<string, string[]>
}

const pad = (value: number, width: number) => String(value).padStart(width, '0')

function tokenValue(token: string, card: NameCard, index: number): string {
  const [name, ...rest] = token.split(':')
  const argument = rest.join(':').trim()
  const date = /^(\d{4})-(\d{2})-(\d{2})/.exec(card.date || '')
  switch (name.trim().toLowerCase()) {
    case 'name': return card.stem
    case 'n': return pad(index + 1, Math.min(8, Number(argument) || 1))
    case 'date': return date ? date[0] : ''
    case 'year': return date ? date[1] : ''
    case 'month': return date ? date[2] : ''
    case 'rating': return card.rating ? String(card.rating) : ''
    case 'resolution': return card.width && card.height ? `${card.width}x${card.height}` : ''
    case 'folder': return card.folder
    case 'id': return String(card.id)
    case 'tags': return (card.tags.get(argument.toLowerCase()) || []).join(', ')
    default: return `{${token}}`
  }
}

/** Characters that some file system rejects, and names Windows cannot open. */
export function safeFileName(value: string): string {
  const name = value.replace(/[/\\:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim().replace(/^\.+|[. ]+$/g, '').trim()
  return /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(name) ? `${name}_` : name
}

export function fillNameTemplate(template: string, card: NameCard, index: number): string {
  const filled = template.replace(/\{([^{}]+)\}/g, (_match, token: string) => tokenValue(token, card, index))
  // An empty value leaves "Name - " or "[]" behind.
  return safeFileName(filled.replace(/\(\s*\)|\[\s*\]/g, ' ').replace(/^[\s\-_,]+|[\s\-_,]+$/g, ''))
}

/** `{tags:People}/{year}` → folders; a level without a value is left out. */
export function fillFolderTemplate(template: string, card: NameCard, index: number): string[] {
  return template.split(/[/\\]/).map((level) => fillNameTemplate(level, card, index)).filter(Boolean)
}

export function cleanName(stem: string): string {
  return safeFileName(stem.replace(/[._]+/g, ' ').replace(/\(\s*\)|\[\s*\]/g, ' ').replace(/\s+-(?:\s+-)+\s+/g, ' - '))
}

export const titleCase = (stem: string) =>
  stem.toLowerCase().replace(/(^|[\s\-_.([])(\p{L})/gu, (_match, before: string, letter: string) => before + letter.toUpperCase())

/** Words for exact comparison: no guessing, because the result is written to cards. */
export const plainWords = (text: string) =>
  text.normalize('NFC').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim()
