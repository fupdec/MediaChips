import {describe, expect, it, beforeEach} from 'vitest'
import {
  clearMediaTagDrag,
  encodeMediaTagDragPayload,
  getActiveMediaTagDragPayload,
  isMediaTagDragActive,
  isMediaTagDragEvent,
  parseMediaTagDragPayload,
  setMediaTagDragActive,
  writeMediaTagDragPayload,
  readMediaTagDragPayload,
} from './mediaTagDrag'

describe('mediaTagDrag', () => {
  beforeEach(() => {
    clearMediaTagDrag()
  })

  it('round-trips payload JSON', () => {
    const encoded = encodeMediaTagDragPayload({
      tagId: 12,
      metaId: 3,
      sourceMediaId: 99,
      name: 'Action',
    })
    expect(parseMediaTagDragPayload(encoded)).toEqual({
      tagId: 12,
      metaId: 3,
      sourceMediaId: 99,
      name: 'Action',
      icon: undefined,
      color: undefined,
    })
  })

  it('rejects invalid payloads', () => {
    expect(parseMediaTagDragPayload('')).toBeNull()
    expect(parseMediaTagDragPayload('{')).toBeNull()
    expect(parseMediaTagDragPayload(JSON.stringify({tagId: 0, metaId: 1, sourceMediaId: 2}))).toBeNull()
    expect(parseMediaTagDragPayload(JSON.stringify({tagId: 3, metaId: 1}))).toEqual({
      tagId: 3,
      metaId: 1,
      sourceMediaId: 0,
      name: undefined,
      icon: undefined,
      color: undefined,
    })
  })

  it('detects mime type on drag events', () => {
    expect(isMediaTagDragEvent({
      dataTransfer: {
        types: ['application/x-mediachips-media-tag', 'text/plain'],
      } as DataTransfer,
    })).toBe(true)
    expect(isMediaTagDragEvent({
      dataTransfer: {
        types: ['Files'],
      } as DataTransfer,
    })).toBe(false)
  })

  it('makes a sidebar tag available to card drops without a source media', () => {
    const data = new Map<string, string>()
    const transfer = {
      setData: (type: string, value: string) => data.set(type, value),
      getData: (type: string) => data.get(type) || '',
      get types() { return [...data.keys()] },
      effectAllowed: 'none',
    } as DataTransfer
    const event = {dataTransfer: transfer} as DragEvent
    expect(writeMediaTagDragPayload(event, {
      tagId: 12, metaId: 3, name: 'Action', icon: 'tag', color: '#ff0000',
    })).toBe(true)
    expect(transfer.effectAllowed).toBe('copyMove')
    expect(isMediaTagDragActive()).toBe(true)
    expect(isMediaTagDragEvent(event)).toBe(true)
    expect(readMediaTagDragPayload(event)).toEqual({
      tagId: 12, metaId: 3, sourceMediaId: 0,
      name: 'Action', icon: 'tag', color: '#ff0000',
    })
    clearMediaTagDrag()
    expect(isMediaTagDragActive()).toBe(false)
  })

  it('tracks active drag state', () => {
    expect(isMediaTagDragActive()).toBe(false)
    setMediaTagDragActive(true)
    expect(isMediaTagDragActive()).toBe(true)
    clearMediaTagDrag()
    expect(isMediaTagDragActive()).toBe(false)
  })

  it('exposes the active payload only while a drag is active', () => {
    setMediaTagDragActive(true, {tagId: 5, metaId: 2, name: 'Night'})
    expect(getActiveMediaTagDragPayload()).toMatchObject({tagId: 5, name: 'Night'})
    setMediaTagDragActive(true)
    expect(getActiveMediaTagDragPayload()).toMatchObject({tagId: 5})
    clearMediaTagDrag()
    expect(getActiveMediaTagDragPayload()).toBeNull()
    setMediaTagDragActive(true)
    expect(getActiveMediaTagDragPayload()).toBeNull()
  })
})
