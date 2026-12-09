import {describe, expect, it} from 'vitest'
import {resolveStudioEnrichTargets} from './studioEnrichTargets'
import type {Meta, Tag} from '@/types/stores'

const meta = {id: 8, name: 'Studio'} as Meta
const tag = (id: number, extra: Partial<Tag> = {}) => ({id, name: `S${id}`, ...extra}) as Tag

describe('resolveStudioEnrichTargets', () => {
  it('keeps empty new studios and skips ones that already have data', () => {
    const targets = resolveStudioEnrichTargets(
      [
        {tagId: 1, metaId: 8, providerId: 'abc'},
        {tagId: 2, metaId: 8},
        {tagId: 3, metaId: 8},
      ],
      [tag(1), tag(2, {bookmark: 'https://x'}), tag(3, {synonyms: 'x'})],
      [meta],
    )
    expect(targets).toEqual([{tag: tag(1), meta, providerId: 'abc'}])
  })
})
