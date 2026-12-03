import {describe, expect, it} from 'vitest'
import {listSnapshotEntries, newestSnapshotAge, parseSnapshotName, selectSnapshotsToRemove, snapshotFileName} from './librarySnapshotRotation'

const HOUR = 3_600_000
const DAY = 24 * HOUR
const now = Date.UTC(2026, 11, 3, 12)

describe('library snapshot rotation', () => {
  it('round-trips names and ignores foreign files', () => {
    const name = snapshotFileName(new Date(now), 'purge')
    expect(name).toBe('snapshot-2026-12-03T12-00-00-000Z-purge.sqlite.gz')
    expect(parseSnapshotName(name)).toEqual({name, time: now})
    expect(parseSnapshotName('pre-upgrade-2026-12-03T12-00-00-000Z.sqlite')).toBeNull()
    expect(parseSnapshotName(`${name}.partial`)).toBeNull()
    expect(listSnapshotEntries(['notes.txt', name])).toHaveLength(1)
  })

  it('keeps the newest three, one per day for a week and one per week for four weeks', () => {
    // A snapshot every 6 hours for 60 days.
    const entries = Array.from({length: 240}, (_, i) => ({name: snapshotFileName(new Date(now - i * 6 * HOUR), 'scheduled'), time: now - i * 6 * HOUR}))
    const removed = new Set(selectSnapshotsToRemove(entries, now))
    const kept = entries.filter(entry => !removed.has(entry.name))
    expect(kept.slice(0, 3).map(entry => entry.time)).toEqual([now, now - 6 * HOUR, now - 12 * HOUR])
    for (let day = 0; day < 7; day += 1) expect(kept.some(entry => Math.floor((now - entry.time) / DAY) === day)).toBe(true)
    for (let week = 0; week < 4; week += 1) expect(kept.some(entry => Math.floor((now - entry.time) / (7 * DAY)) === week)).toBe(true)
    expect(kept.length).toBeLessThanOrEqual(3 + 7 + 4)
    expect(kept.every(entry => now - entry.time < 28 * DAY)).toBe(true)
  })

  it('never removes the only snapshots there are, however old', () => {
    const old = [{name: 'a', time: now - 400 * DAY}, {name: 'b', time: now - 300 * DAY}]
    expect(selectSnapshotsToRemove(old, now)).toEqual([])
    expect(newestSnapshotAge(old, now)).toBe(300 * DAY)
    expect(newestSnapshotAge([], now)).toBe(Infinity)
  })
})
