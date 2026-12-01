import {describe, expect, it} from 'vitest'
import {resolvePerformerEnrichTargets} from './performerEnrichTargets'
import type {Meta, Tag} from '@/types/stores'

const meta = {id: 5, name: 'Performers'} as Meta
const tag = (id: number, extra: Partial<Tag> = {}) => ({id, name: `T${id}`, metaId: 5, ...extra}) as Tag

describe('resolvePerformerEnrichTargets', () => {
  it('returns each known name-only tag once', () => {
    const targets = resolvePerformerEnrichTargets(
      [{tagId: 1, metaId: 5}, {tagId: 1, metaId: 5}, {tagId: 2, metaId: 5}],
      [tag(1), tag(2)],
      [meta],
    )
    expect(targets.map((t) => t.tag.id)).toEqual([1, 2])
    expect(targets[0].meta).toBe(meta)
  })

  it('skips tags or categories that are unknown', () => {
    expect(resolvePerformerEnrichTargets([{tagId: 9, metaId: 5}], [tag(1)], [meta])).toEqual([])
    expect(resolvePerformerEnrichTargets([{tagId: 1, metaId: 99}], [tag(1)], [meta])).toEqual([])
  })

  it('skips tags that already carry data', () => {
    const tags = [tag(1, {synonyms: 'a'}), tag(2, {country: 'US'} as Partial<Tag>), tag(3, {bookmark: 'x'}), tag(4)]
    const targets = resolvePerformerEnrichTargets(
      [1, 2, 3, 4].map((tagId) => ({tagId, metaId: 5})),
      tags,
      [meta],
    )
    expect(targets.map((t) => t.tag.id)).toEqual([4])
  })
})
