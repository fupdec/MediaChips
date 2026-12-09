import {describe, expect, it} from 'vitest'
import type {HistoryField} from '@shared/changeHistory'
import {groupHistoryFields} from './groupHistoryFields'

const field = (id: number, entityType: HistoryField['entityType'], entityId: number): HistoryField => ({
  id, entityType, entityId, entityName: 'Example', field: 'rating', fieldLabel: 'Rating', before: 0, after: 5, restoredAt: null,
})

describe('groupHistoryFields', () => {
  it('groups interleaved fields while preserving entity and field order', () => {
    const fields = [field(1, 'media', 1), field(2, 'media', 2), field(3, 'media', 1)]
    const groups = groupHistoryFields(fields)
    expect(groups.map(group => group.key)).toEqual(['media:1', 'media:2'])
    expect(groups[0].fields).toEqual([fields[0], fields[2]])
    expect(groups[1].fields).toEqual([fields[1]])
    expect(fields.map(item => item.id)).toEqual([1, 2, 3])
  })

  it('keeps different entity types with the same id separate', () => {
    expect(groupHistoryFields([field(1, 'media', 1), field(2, 'tag', 1), field(3, 'mark', 1)])).toHaveLength(3)
  })

  it('returns no groups for empty history', () => {
    expect(groupHistoryFields([])).toEqual([])
  })

  it('hides every combination of empty before and after values, including chip wrappers', () => {
    const empty = [null, undefined, '', {value: null}, {value: undefined}, {value: ''}]
    for (const before of empty) {
      for (const after of empty) {
        expect(groupHistoryFields([{...field(1, 'media', 1), before, after}])).toEqual([])
      }
    }
  })

  it('keeps additions and removals, including zero and false', () => {
    for (const value of [0, false, '0', 'false', 'text', {value: 0}, {value: false}, [], {}]) {
      expect(groupHistoryFields([{...field(1, 'media', 1), before: null, after: value}])).toHaveLength(1)
      expect(groupHistoryFields([{...field(1, 'media', 1), before: value, after: ''}])).toHaveLength(1)
    }
  })

  it('does not leave empty entity headers or hide meaningful record properties', () => {
    const visible = {...field(2, 'media', 2), before: null, after: {value: null, text: 'Marker'}}
    const groups = groupHistoryFields([{...field(1, 'media', 1), before: null, after: {value: null}}, visible])
    expect(groups.map(group => group.key)).toEqual(['media:2'])
    expect(groups[0].fields).toEqual([visible])
  })
})
