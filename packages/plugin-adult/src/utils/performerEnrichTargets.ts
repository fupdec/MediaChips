import type {Meta, Tag} from '@/types/stores'

export interface PerformerEnrichTarget {
  tag: Tag
  meta: Meta
}

/**
 * Turns "tags created while applying a scene" into tags worth enriching: each tag once, only if
 * both the tag and its category are known and it still has nothing but a name (no synonyms,
 * country, bookmark or image-bearing data), so an enrichment can never overwrite user data.
 */
export function resolvePerformerEnrichTargets(
  created: Array<{tagId: number; metaId: number}>,
  tags: Tag[],
  metas: Meta[],
): PerformerEnrichTarget[] {
  const seen = new Set<number>()
  const targets: PerformerEnrichTarget[] = []

  for (const {tagId, metaId} of created) {
    if (seen.has(tagId)) continue
    seen.add(tagId)

    const tag = tags.find((entry) => Number(entry.id) === Number(tagId))
    const meta = metas.find((entry) => Number(entry.id) === Number(metaId))
    if (!tag || !meta) continue
    if (tag.synonyms || tag.country || tag.bookmark) continue

    targets.push({tag, meta})
  }

  return targets
}
