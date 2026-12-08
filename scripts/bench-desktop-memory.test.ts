import {describe, expect, it} from 'vitest'
import {
  classifyCommand,
  formatSnapshotTable,
  isMediaChipsCandidate,
  parsePsLines,
  selectMediaChipsProcesses,
  summarizeMemorySnapshot,
  truncateCommand,
} from './bench-desktop-memory.mjs'

const repo = '/Users/vit/Desktop/work/mediachips-legacy/mediaChips'

describe('parsePsLines', () => {
  it('parses pid ppid rss command rows', () => {
    const rows = parsePsLines(`
  10  1  2048 /Applications/MediaChips.app/Contents/MacOS/MediaChips
  11 10 40960 /Applications/MediaChips.app/Contents/Frameworks/MediaChips Helper (Renderer).app/Contents/MacOS/MediaChips Helper (Renderer)
`)
    expect(rows).toEqual([
      {
        pid: 10,
        ppid: 1,
        rssKb: 2048,
        command: '/Applications/MediaChips.app/Contents/MacOS/MediaChips',
      },
      {
        pid: 11,
        ppid: 10,
        rssKb: 40960,
        command: '/Applications/MediaChips.app/Contents/Frameworks/MediaChips Helper (Renderer).app/Contents/MacOS/MediaChips Helper (Renderer)',
      },
    ])
  })
})

describe('classifyCommand', () => {
  it('labels api, electron helpers and packaged main', () => {
    expect(classifyCommand('node .backend-build/app/server.js')).toBe('api')
    expect(classifyCommand(`${repo}/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron .`)).toBe('main')
    expect(classifyCommand('…/Electron Helper (Renderer).app/…/Electron Helper (Renderer)')).toBe('renderer')
    expect(classifyCommand('…/Electron Helper (GPU).app/…')).toBe('gpu')
    expect(classifyCommand('/Applications/MediaChips.app/Contents/MacOS/MediaChips')).toBe('main')
  })
})

describe('selectMediaChipsProcesses', () => {
  it('keeps the Electron tree and relative standalone API, skips Cursor', () => {
    const rows = parsePsLines(`
  100   1 100000 /Applications/Cursor.app/Contents/MacOS/Cursor
  101 100 200000 Cursor Helper (Renderer)
  200   1  50000 ${repo}/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron .
  201 200 300000 ${repo}/node_modules/electron/dist/Electron.app/Contents/Frameworks/Electron Helper (Renderer).app/Contents/MacOS/Electron Helper (Renderer)
  202 200 150000 ${repo}/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron .backend-build/app/server.js
  300   1 700000 node .backend-build/app/server.js
  301   1  30000 node ${repo}/node_modules/.bin/nodemon --exec "node .backend-build/app/server.js"
`)
    const selected = selectMediaChipsProcesses(rows, {repoMarker: repo})
    const pids = selected.map((p) => p.pid).sort((a, b) => a - b)
    expect(pids).toEqual([200, 201, 202, 300, 301])
    expect(selected.find((p) => p.pid === 201)?.role).toBe('renderer')
    expect(selected.find((p) => p.pid === 202)?.role).toBe('api')
    expect(selected.find((p) => p.pid === 300)?.role).toBe('api')
    expect(selected.find((p) => p.pid === 301)?.role).toBe('nodemon')
  })

  it('pulls helpers that only appear as children of a seeded main', () => {
    const rows = parsePsLines(`
  10 1 10000 ${repo}/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron .
  11 10 80000 /private/var/folders/xx/Electron Helper (GPU).app/Contents/MacOS/Electron Helper (GPU)
`)
    const selected = selectMediaChipsProcesses(rows, {repoMarker: repo})
    expect(selected.map((p) => p.pid).sort((a, b) => a - b)).toEqual([10, 11])
    expect(selected.find((p) => p.pid === 11)?.role).toBe('gpu')
  })
})

describe('isMediaChipsCandidate', () => {
  it('accepts relative server.js without the absolute repo path', () => {
    expect(isMediaChipsCandidate(
      {pid: 1, ppid: 0, rssKb: 1, command: 'node .backend-build/app/server.js'},
      {repoMarker: repo},
    )).toBe(true)
  })
})

describe('summarizeMemorySnapshot', () => {
  it('sums desktop roles and truncates commands', () => {
    const snapshot = summarizeMemorySnapshot([
      {pid: 1, ppid: 0, rssKb: 102400, rssMb: 100, role: 'main', command: 'main'},
      {pid: 2, ppid: 1, rssKb: 204800, rssMb: 200, role: 'renderer', command: 'r'},
      {pid: 3, ppid: 1, rssKb: 51200, rssMb: 50, role: 'api', command: 'api'},
      {pid: 4, ppid: 1, rssKb: 10240, rssMb: 10, role: 'vite', command: 'vite'},
    ], {label: 'idle', at: '2026-01-01T00:00:00.000Z'})
    expect(snapshot.desktopRssMb).toBe(350)
    expect(snapshot.totalRssMb).toBe(360)
    expect(snapshot.byRole.renderer.rssMb).toBe(200)
    expect(truncateCommand('a'.repeat(20), 10)).toBe(`${'a'.repeat(9)}…`)
    expect(formatSnapshotTable(snapshot)).toContain('desktop RSS')
    expect(formatSnapshotTable(snapshot)).toContain('[idle]')
  })
})
