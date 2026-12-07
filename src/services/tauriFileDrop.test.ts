import {afterEach, describe, expect, it} from 'vitest'
import {createNativeFileDragReplayer, takeTauriDroppedPaths} from './tauriFileDrop'

describe('createNativeFileDragReplayer', () => {
  const seen: Array<{type: string; target: string; paths: string[]; x: number}> = []
  const record = (event: Event) => {
    seen.push({
      type: event.type,
      target: (event.target as Element).id || (event.target as Element).tagName,
      paths: event.type === 'drop' ? takeTauriDroppedPaths() : [],
      x: (event as MouseEvent).clientX,
    })
  }
  const types = ['dragenter', 'dragover', 'dragleave', 'drop']

  afterEach(() => {
    for (const type of types) document.removeEventListener(type, record, true)
    seen.length = 0
    document.body.innerHTML = ''
  })

  it('replays a native drag as DOM events and hands the paths to the drop handler only', () => {
    document.body.innerHTML = '<div id="zone"></div>'
    for (const type of types) document.addEventListener(type, record, true)
    const replay = createNativeFileDragReplayer()

    replay({type: 'enter', paths: ['C:\\Videos\\a.mp4', 'C:\\Videos\\b.mkv'], x: 10, y: 20})
    replay({type: 'over', x: 11, y: 21})
    replay({type: 'drop', paths: ['C:\\Videos\\a.mp4', 'C:\\Videos\\b.mkv'], x: 11, y: 21})

    expect(seen.map((e) => e.type)).toEqual(['dragenter', 'dragover', 'dragover', 'drop'])
    expect(seen[0].x).toBe(10)
    expect(seen[3].paths).toEqual(['C:\\Videos\\a.mp4', 'C:\\Videos\\b.mkv'])
    // Consumed by the handler, and never left over for a later drop.
    expect(takeTauriDroppedPaths()).toEqual([])
  })

  it('clears unhandled drop paths and reports leaving outside the window', () => {
    const replay = createNativeFileDragReplayer()
    replay({type: 'enter', paths: ['/m/a.mp4'], x: 1, y: 1})
    replay({type: 'drop', paths: [], x: 1, y: 1})
    expect(takeTauriDroppedPaths()).toEqual([])

    for (const type of types) document.addEventListener(type, record, true)
    replay({type: 'enter', paths: ['/m/a.mp4'], x: 1, y: 1})
    replay({type: 'leave'})
    expect(seen.at(-1)).toMatchObject({type: 'dragleave', x: -1})
  })
})
