import type { Meta } from '@/types/stores'

export interface ScraperPerformer {
  slug?: string
  posters?: unknown[]
  [key: string]: unknown
}

export interface ScraperPerformerSearchResponse {
  data?: ScraperPerformer[]
  [key: string]: unknown
}

export const SCRAPER_IMAGE_SLOTS = [
  'main',
  'avatar',
  'header',
] as const

export type ScraperImageSlot = (typeof SCRAPER_IMAGE_SLOTS)[number]

export interface ScraperPoster {
  id: string | number
  url: string
  size: number
  width?: number
  height?: number
}

export interface ScraperImageAssignment {
  url: string
  type: ScraperImageSlot
}

export interface ScraperSelectedResult {
  name?: string | null
  aliases?: string[]
  bio?: string | null
  extras?: Record<string, unknown>
  posters?: ScraperPoster[]
  /** Profile picture of the performer (TPDB), used when it is not among the posters. */
  image?: string | null
}

export interface ScraperPinnedItem {
  scraper?: string
  pinnedMetaId?: number
  metaId?: number
  meta?: Meta
  [key: string]: unknown
}

export interface ScraperTransferField {
  dataType?: string
  valueCurrent: unknown
  valueReserved: unknown
  valueScraper?: unknown
  isTagExists?: boolean
  scrapedTags?: import('../utils/sceneScraperTags').SceneScraperTagEntry[]
  key: string
  meta: Meta
  isTransfered: boolean
  isAlreadyContain?: boolean
}

export interface ScraperMultiplePerformer {
  performer: { id: number | string; name?: string }
  result: ScraperSelectedResult
  status?: 'pending' | 'searching' | 'applying' | 'done' | 'error' | 'not_found'
  error?: string
  errorDetail?: string
  tagName?: string
  matchedName?: string
}
