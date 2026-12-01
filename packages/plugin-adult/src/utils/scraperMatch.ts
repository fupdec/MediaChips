import orderBy from 'lodash/orderBy'
import type { ScraperPerformer } from '../types/scraper'

function normalizeQuery(value: string): string {
  return value.trim().toLowerCase()
}

function toSlug(value: string): string {
  return normalizeQuery(value).replaceAll(' ', '-')
}

function getPerformerName(performer: ScraperPerformer): string {
  return typeof performer.name === 'string' ? performer.name : ''
}

function getPosterCount(performer: ScraperPerformer): number {
  return Array.isArray(performer.posters) ? performer.posters.length : 0
}

function getMatchScore(query: string, performer: ScraperPerformer): number {
  const normalizedQuery = normalizeQuery(query)
  if (!normalizedQuery) return 0

  const slug = toSlug(query)
  const performerSlug = typeof performer.slug === 'string' ? performer.slug.toLowerCase() : ''
  if (performerSlug && performerSlug === slug) return 1000

  const name = normalizeQuery(getPerformerName(performer))
  if (!name) return getPosterCount(performer)

  if (name === normalizedQuery) return 900
  if (name.startsWith(normalizedQuery)) return 700
  if (name.includes(normalizedQuery)) return 500
  if (normalizedQuery.includes(name)) return 400

  return getPosterCount(performer)
}

export function findBestMatchingPerformer(
  query: string,
  performers: ScraperPerformer[] = [],
): ScraperPerformer | null {
  if (!performers.length) return null

  const sorted = orderBy(
    performers,
    [(performer) => getMatchScore(query, performer), getPosterCount],
    ['desc', 'desc'],
  )

  return sorted[0] || null
}

function getAliases(performer: ScraperPerformer): string[] {
  const aliases = performer.aliases
  return Array.isArray(aliases)
    ? aliases.map((alias) => normalizeQuery(String(alias ?? ''))).filter(Boolean)
    : []
}

/**
 * Strict variant for unattended enrichment: only a performer whose slug, name or alias is the
 * queried name qualifies. `findBestMatchingPerformer` falls back to "most posters", which is fine
 * when the user confirms the result but would attach a stranger's data to a new tag.
 */
export function findConfidentPerformerMatch(
  query: string,
  performers: ScraperPerformer[] = [],
): ScraperPerformer | null {
  const normalizedQuery = normalizeQuery(query)
  if (!normalizedQuery) return null

  const slug = toSlug(query)
  const matches = performers.filter((performer) => {
    const performerSlug = typeof performer.slug === 'string' ? performer.slug.toLowerCase() : ''
    return (performerSlug && performerSlug === slug)
      || normalizeQuery(getPerformerName(performer)) === normalizedQuery
      || getAliases(performer).includes(normalizedQuery)
  })

  return orderBy(matches, [getPosterCount], ['desc'])[0] || null
}
