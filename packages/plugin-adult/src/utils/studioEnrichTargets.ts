import type {Meta, Tag} from '@/types/stores'

export interface StudioEnrichTarget {
  tag: Tag
  meta: Meta
  providerId?: string | null
}

/**
 * Newly created studio tags that are still name-only and worth filling from ThePornDB /sites.
 */
export function resolveStudioEnrichTargets(
  created: Array<{tagId: number; metaId: number; providerId?: string | null}>,
  tags: Tag[],
  metas: Meta[],
): StudioEnrichTarget[] {
  const seen = new Set<number>()
  const targets: StudioEnrichTarget[] = []

  for (const {tagId, metaId, providerId} of created) {
    if (seen.has(tagId)) continue
    seen.add(tagId)

    const tag = tags.find((entry) => Number(entry.id) === Number(tagId))
    const meta = metas.find((entry) => Number(entry.id) === Number(metaId))
    if (!tag || !meta) continue
    if (tag.synonyms || tag.bookmark) continue

    targets.push({tag, meta, providerId})
  }

  return targets
}
