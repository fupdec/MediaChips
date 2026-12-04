import {beforeEach, describe, expect, it} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useAppStore} from './app'
import type {Meta, Tag} from '@shared/entities/meta'

const tag = (id: number, metaId: number | undefined, name = `t${id}`) => ({id, metaId, name}) as Tag
const meta = (id: number) => ({id, name: `m${id}`}) as Meta

describe('app store catalog indexes', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('looks tags and categories up by id', () => {
    const store = useAppStore()
    store.tags = [tag(1, 10), tag(2, 20)]
    store.meta = [meta(10), meta(20)]

    expect(store.getTagById(2)?.name).toBe('t2')
    expect(store.getTagById(3)).toBeUndefined()
    expect(store.getMetaById(10)?.name).toBe('m10')
  })

  it('groups tags by category in catalog order and skips tags without one', () => {
    const store = useAppStore()
    store.tags = [tag(1, 10), tag(2, 20), tag(3, 10), tag(4, undefined)]

    expect(store.getTagsByMetaId(10).map((t) => t.id)).toEqual([1, 3])
    expect(store.getTagsByMetaId(99)).toEqual([])
    expect([...store.tagsGroupedByMetaId.keys()]).toEqual([10, 20])
  })

  it('hands out copies, so callers can sort without touching the index', () => {
    const store = useAppStore()
    store.tags = [tag(1, 10, 'b'), tag(2, 10, 'a')]

    store.getTagsByMetaId(10).reverse()
    expect(store.getTagsByMetaId(10).map((t) => t.id)).toEqual([1, 2])
  })

  it('follows catalog changes', () => {
    const store = useAppStore()
    store.tags = [tag(1, 10)]
    expect(store.getTagById(1)).toBeDefined()

    store.tags.push(tag(2, 10))
    expect(store.getTagsByMetaId(10).map((t) => t.id)).toEqual([1, 2])

    store.tags[0].metaId = 20
    expect(store.getTagsByMetaId(20).map((t) => t.id)).toEqual([1])

    store.tags = []
    expect(store.getTagById(1)).toBeUndefined()
  })
})
