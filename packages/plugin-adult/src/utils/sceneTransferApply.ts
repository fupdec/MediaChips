import type { ScraperTransferField } from '../types/scraper'

function normalizeNameList(value: unknown): string[] {
  if (!Array.isArray(value)) return []

  return value
    .map((entry) => String(entry ?? '').trim())
    .filter(Boolean)
}

function areNameListsEqual(current: unknown, reserved: unknown): boolean {
  const currentNames = normalizeNameList(current)
  const reservedNames = normalizeNameList(reserved)

  if (currentNames.length !== reservedNames.length) return false

  const reservedSet = new Set(reservedNames.map((name) => name.toLowerCase()))
  return currentNames.every((name) => reservedSet.has(name.toLowerCase()))
}

function syncArrayValueFromTags(item: ScraperTransferField) {
  if (!item.scrapedTags?.length) return

  const reservedNames = normalizeNameList(item.valueReserved)
  const reservedLower = new Set(reservedNames.map((name) => name.toLowerCase()))
  const merged = [...reservedNames]

  for (const tag of item.scrapedTags) {
    if (!tag.selected || tag.alreadyAssigned) continue

    const normalized = tag.name.toLowerCase()
    if (reservedLower.has(normalized)) continue

    merged.push(tag.name)
    reservedLower.add(normalized)
  }

  item.valueCurrent = merged
  item.isTransfered = !areNameListsEqual(merged, item.valueReserved)
}

function transferField(item: ScraperTransferField) {
  if (item.isTransfered || item.isAlreadyContain) return

  if (item.dataType === 'array' && item.scrapedTags?.length) {
    for (const tag of item.scrapedTags) {
      if (!tag.alreadyAssigned) {
        tag.selected = true
      }
    }
    syncArrayValueFromTags(item)
    return
  }

  if (item.dataType === 'bookmark' || item.dataType === 'mediaName') {
    item.valueCurrent = item.valueScraper
  } else {
    item.valueCurrent = item.valueScraper
  }

  item.isTransfered = true
}

export function applyTransferAllToFields(fields: ScraperTransferField[]): ScraperTransferField[] {
  for (const item of fields) {
    if (!item.isAlreadyContain) {
      transferField(item)
    }
  }

  return fields
}

function isEmptyTransferValue(value: unknown): boolean {
  if (value == null) return true
  if (typeof value === 'string') return value.trim() === ''
  if (Array.isArray(value)) return value.length === 0
  return false
}

function normalizeNameForCompare(value: unknown): string {
  return String(value ?? '').trim().toLowerCase()
}

/**
 * Conservative variant of "transfer everything" for unattended runs: scraped values only fill
 * fields that are still empty, so data the user entered is never replaced. List fields (tags,
 * performers) are additive anyway and always transfer. A card whose name is still the one derived
 * from the file name counts as empty, so a brand-new file gets its real title.
 */
export function applyTransferToEmptyFields(
  fields: ScraperTransferField[],
  {placeholderNames = []}: {placeholderNames?: Array<string | null | undefined>} = {},
): ScraperTransferField[] {
  const placeholders = new Set(placeholderNames.map(normalizeNameForCompare).filter(Boolean))

  for (const item of fields) {
    if (item.isAlreadyContain) continue

    if (item.dataType !== 'array') {
      const placeholderCurrent = item.dataType === 'mediaName'
        && placeholders.has(normalizeNameForCompare(item.valueCurrent))
      if (!isEmptyTransferValue(item.valueCurrent) && !placeholderCurrent) continue
    }

    transferField(item)
  }

  return fields
}
