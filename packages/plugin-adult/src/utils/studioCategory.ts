import type {Meta} from '@/types/stores'

type AssignedScraperRow = {
  metaId?: number | null
  scraper?: string | null
}

const STUDIO_NAME_RE = /^(studio|studios|website|websites|site|sites|студия|студии|сайт|сайты)$/iu

/** True when this tag category is the scene-scraper Studio (or a clear name alias). */
export function isStudioCategory(
  meta?: Meta | null,
  assigned?: AssignedScraperRow[] | null,
): boolean {
  if (!meta?.id) return false
  if (meta.type != null && meta.type !== 'array') return false

  const metaId = Number(meta.id)
  if (assigned?.some((row) => Number(row.metaId) === metaId && row.scraper === 'studio')) {
    return true
  }

  return STUDIO_NAME_RE.test(String(meta.name || '').trim())
}
