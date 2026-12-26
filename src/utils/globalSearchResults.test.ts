import {describe, expect, it} from 'vitest'
import type {SettingsSearchItem} from '@/utils/settingsNavigation'
import {
  buildFlatResults,
  buildMediaGroups,
  buildTagGroups,
  getMatchedSynonymsText,
  getMatchedTags,
  matchedTagChipLabel,
  navigableRowIndices,
  selectionAfterUpdate,
  normalizeSearchMedia,
  normalizeSearchTags,
  shouldShowMatchedSynonyms,
  sortGroups,
  type FlatResultRow,
  type GlobalSearchTag,
  type SearchGroup,
} from './globalSearchResults'

const mediaTypes = [{id: 1, name: 'Videos', icon: 'video'}, {id: 2, name: 'Images', icon: 'image'}]
const metas = [{id: 10, name: 'Studios', icon: 'domain'}, {id: 20, name: 'Actors', icon: 'account'}]
const titles = {tags: 'Tags', filtered: 'Filtered', settings: 'Settings', documentation: 'Docs'}

const media = (id: number, mediaTypeId: number) => normalizeSearchMedia([{id, name: `m${id}`, mediaTypeId}])[0]
const tag = (id: number, metaId: number) => normalizeSearchTags([{id, name: `t${id}`, metaId}])[0]
const setting = (section: string) => ({tab: 'appearance', section, title: section}) as unknown as SettingsSearchItem

function group(id: string, count: number, extra: Partial<SearchGroup> = {}): SearchGroup {
  return {
    group_id: id,
    is_media: id.startsWith('media'),
    data: Array.from({length: count}, (_, index) => media(index + 1, 1)),
    ...extra,
  }
}

describe('normalizing API results', () => {
  it('turns nulls and empty matches into undefined', () => {
    expect(normalizeSearchMedia([{id: 1, name: null, matchedBookmark: '', matchedContent: '', matchedTags: []}])[0])
      .toMatchObject({name: undefined, matchedBookmark: undefined, matchedContent: undefined, matchedTags: undefined})
    expect(normalizeSearchTags([{id: 2, name: 'A', synonyms: null, metaId: null}])[0])
      .toMatchObject({synonyms: undefined, metaId: undefined})
  })
})

describe('grouping and ordering', () => {
  it('groups media by type and tags by category, dropping unknown ones', () => {
    const mediaGroups = buildMediaGroups([media(1, 2), media(2, 1), media(3, 2), media(4, 99)], mediaTypes, (type) => type.name)
    expect(mediaGroups.map((g) => [g.group_id, g.name, g.data.length])).toEqual([['media-1', 'Videos', 1], ['media-2', 'Images', 2]])
    const tagGroups = buildTagGroups([tag(1, 20), tag(2, 30)], metas)
    expect(tagGroups).toHaveLength(1)
    expect(tagGroups[0]).toMatchObject({group_id: 'meta-20', name: 'Actors', icon: 'account', is_media: false})
  })

  it('puts tag groups first and keeps the library order of categories and types', () => {
    const groups = [
      ...buildMediaGroups([media(1, 2), media(2, 1)], mediaTypes, (type) => type.name),
      ...buildTagGroups([tag(1, 20), tag(2, 10)], metas),
    ]
    expect(sortGroups(groups, mediaTypes, metas).map((g) => g.group_id)).toEqual(['meta-10', 'meta-20', 'media-1', 'media-2'])
  })
})

describe('indexed group ordering', () => {
  it('preserves first duplicate positions, unknown IDs, stable ties and in-place sorting', () => {
    const catalog = [{id: 2}, {id: 1}, {id: 2}, {id: NaN}]
    const groups = [
      group('media-1', 0, {mediaTypeId: 1}),
      group('meta-1', 0, {metaId: 1}),
      group('media-2', 0, {mediaTypeId: 2}),
      group('meta-2', 0, {metaId: 2}),
      group('media-unknown', 0, {mediaTypeId: 99}),
      group('meta-unknown', 0, {metaId: 99}),
      group('meta-missing', 0),
      group('media-nan', 0, {mediaTypeId: NaN}),
    ]
    const result = sortGroups(groups, catalog, catalog)
    expect(result).toBe(groups)
    expect(result.map(item => item.group_id)).toEqual([
      'meta-unknown', 'meta-missing', 'meta-2', 'meta-1',
      'media-unknown', 'media-nan', 'media-2', 'media-1',
    ])
    catalog.splice(0, catalog.length, {id: 1}, {id: 2})
    expect(sortGroups(groups, catalog, catalog).map(item => item.group_id)).toEqual([
      'meta-unknown', 'meta-missing', 'meta-1', 'meta-2',
      'media-unknown', 'media-nan', 'media-1', 'media-2',
    ])
    expect(sortGroups([], [], [])).toEqual([])
  })

  it('reads each catalog ID once while sorting many groups', () => {
    let reads = 0
    const catalog = Array.from({length: 100}, (_, id) => ({
      get id() { reads++; return id },
    }))
    const groups = Array.from({length: 100}, (_, index) =>
      group(`meta-${99 - index}`, 0, {metaId: 99 - index}),
    )
    expect(sortGroups(groups, [], catalog).map(item => item.metaId))
      .toEqual(Array.from({length: 100}, (_, id) => id))
    expect(reads).toBe(100)
  })
})

describe('buildFlatResults', () => {
  const all = (g: SearchGroup) => g.data.length

  it('lists groups, a show-more row for hidden or paged results, then settings and docs', () => {
    const rows = buildFlatResults({
      groups: [group('media-1', 3, {nextOffset: 50}), group('media-2', 4)],
      sectioned: false,
      visibleCount: (g) => Math.min(g.data.length, 2),
      settings: [setting('theme')],
      documentation: [setting('intro')],
      titles,
    })
    expect(rows.map((row) => row.id)).toEqual([
      'h-media-1', 'media-1-1', 'media-1-2', 'more-media-1',
      'h-media-2', 'media-2-1', 'media-2-2', 'more-media-2',
      'section-settings', 'setting-appearance-theme',
      'section-documentation', 'doc-intro',
    ])
    expect(rows[3]).toMatchObject({kind: 'show-more', hiddenCount: 1})
  })

  it('omits show-more when everything is visible and nothing is paged', () => {
    const rows = buildFlatResults({groups: [group('media-1', 2)], sectioned: false, visibleCount: all, settings: [], documentation: [], titles})
    expect(rows.map((row) => row.kind)).toEqual(['header', 'item', 'item'])
  })

  it('splits tags and filtered media into sections when tags are pinned, without settings', () => {
    const rows = buildFlatResults({
      groups: [group('media-1', 1), group('meta-10', 1, {is_media: false})],
      sectioned: true,
      visibleCount: all,
      settings: [setting('theme')],
      documentation: [],
      titles,
    })
    expect(rows.map((row) => row.id)).toEqual(['section-tags', 'h-meta-10', 'meta-10-1', 'section-filtered', 'h-media-1', 'media-1-1'])
  })

  it('lets the keyboard land on results, settings and show-more only', () => {
    const rows = buildFlatResults({
      groups: [group('media-1', 2)],
      sectioned: false,
      visibleCount: () => 1,
      settings: [setting('theme')],
      documentation: [],
      titles,
    })
    expect(navigableRowIndices(rows).map((index) => rows[index].kind)).toEqual(['item', 'show-more', 'setting'])
  })
})

describe('selectionAfterUpdate', () => {
  const setting = (id: string) => ({kind: 'setting', id, item: {}}) as unknown as FlatResultRow
  const more = {kind: 'show-more', id: 'more-1'} as unknown as FlatResultRow

  it('follows the picked row when results are inserted above it', () => {
    expect(selectionAfterUpdate([setting('a'), setting('b')], [setting('x'), setting('y'), setting('a'), setting('b')], 1)).toBe(3)
  })

  it('drops the selection together with its row', () => {
    expect(selectionAfterUpdate([setting('a')], [setting('b')], 0)).toBe(-1)
    expect(selectionAfterUpdate([setting('a')], [setting('a')], -1)).toBe(-1)
  })

  it('keeps the place of "show more", where the first revealed item appears', () => {
    expect(selectionAfterUpdate([setting('a'), more], [setting('a'), setting('b'), more], 1)).toBe(1)
    expect(selectionAfterUpdate([setting('a'), more], [setting('a')], 1)).toBe(-1)
  })
})

describe('matched text', () => {
  it('shows matched synonyms of tag rows only', () => {
    const synonymTag = {id: 1, name: 'Ann', synonyms: 'Anna, Annie', matchSource: 'synonym'} as GlobalSearchTag
    expect(getMatchedSynonymsText(synonymTag)).toBe('Anna, Annie')
    expect(getMatchedSynonymsText({...synonymTag, matchedSynonyms: ['Annie']})).toBe('Annie')
    expect(shouldShowMatchedSynonyms(synonymTag, false)).toBe(true)
    expect(shouldShowMatchedSynonyms(synonymTag, true)).toBe(false)
  })

  it('returns matched tag chips for media rows only', () => {
    const item = normalizeSearchMedia([{id: 1, matchedTags: [{id: 3, name: 'Beach'}]}])[0]
    expect(getMatchedTags(item, true)).toEqual([{id: 3, name: 'Beach'}])
    expect(getMatchedTags(item, false)).toEqual([])
  })

  it('labels a chip with whatever the query matched', () => {
    const chip = {id: 1, name: 'Anna Smith', matchedSynonyms: ['Annie'], matchedBookmark: 'favourite scene'}
    expect(matchedTagChipLabel(chip, '')).toBe('Anna Smith')
    expect(matchedTagChipLabel(chip, 'smith')).toBe('Anna Smith')
    expect(matchedTagChipLabel(chip, 'annie')).toBe('Annie')
    expect(matchedTagChipLabel(chip, 'favourite')).toBe('favourite scene')
    expect(matchedTagChipLabel({...chip, matchSource: 'synonym'}, 'zzz')).toBe('Annie')
  })
})
