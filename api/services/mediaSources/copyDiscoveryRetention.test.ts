import Database from 'better-sqlite3'
import {describe, expect, it} from 'vitest'
import {compactCopyDiscoveryHistory, compactFinishedCopyJob, parsePrunedCopyCounts} from './copyDiscoveryRetention'

function setup() {
  const sqlite = new Database(':memory:')
  sqlite.exec(`CREATE TABLE copyDiscoveryJobs (id TEXT PRIMARY KEY, state TEXT NOT NULL, prunedCounts TEXT);
    CREATE TABLE copyDiscoveryItems (id TEXT PRIMARY KEY, jobId TEXT NOT NULL, state TEXT NOT NULL);`)
  const addJob = (id: string, state: string, items: string[]) => {
    sqlite.prepare('INSERT INTO copyDiscoveryJobs (id, state) VALUES (?, ?)').run(id, state)
    items.forEach((itemState, index) => sqlite.prepare('INSERT INTO copyDiscoveryItems VALUES (?, ?, ?)').run(`${id}-${index}`, id, itemState))
  }
  const itemStates = (id: string) => (sqlite.prepare('SELECT state FROM copyDiscoveryItems WHERE jobId = ? ORDER BY id').all(id) as {state: string}[]).map((r) => r.state)
  return {sqlite, addJob, itemStates}
}

describe('copy discovery retention', () => {
  it('keeps actionable rows of a finished job and only counts the rest', () => {
    const {sqlite, addJob, itemStates} = setup()
    addJob('a', 'completed', ['unmatched', 'unmatched', 'existing', 'ambiguous', 'attached', 'failed', 'dismissed'])
    expect(compactFinishedCopyJob(sqlite, 'a')).toBe(3)
    expect(itemStates('a')).toEqual(['ambiguous', 'attached', 'failed', 'dismissed'])
    const row = sqlite.prepare('SELECT prunedCounts FROM copyDiscoveryJobs WHERE id = ?').get('a') as {prunedCounts: string}
    expect(parsePrunedCopyCounts(row.prunedCounts)).toEqual({unmatched: 2, existing: 1})
  })

  it('never touches a job that is still running', () => {
    const {sqlite, addJob, itemStates} = setup()
    addJob('live', 'verifying', ['unmatched', 'candidate'])
    expect(compactFinishedCopyJob(sqlite, 'live')).toBe(0)
    expect(itemStates('live')).toEqual(['unmatched', 'candidate'])
  })

  it('drops finished jobs beyond the newest 20 and compacts the rest', async () => {
    const {sqlite, addJob} = setup()
    for (let i = 0; i < 25; i += 1) addJob(`job${String(i).padStart(2, '0')}`, 'completed', ['unmatched'])
    addJob('running', 'discovering', ['unmatched'])
    const result = await compactCopyDiscoveryHistory(sqlite, {yieldBetween: async () => {}})
    expect(result.jobsDeleted).toBe(6)
    const jobs = (sqlite.prepare('SELECT id FROM copyDiscoveryJobs ORDER BY rowid').all() as {id: string}[]).map((r) => r.id)
    expect(jobs).toContain('running')
    expect(jobs).not.toContain('job00')
    expect(sqlite.prepare("SELECT COUNT(*) AS n FROM copyDiscoveryItems WHERE state = 'unmatched'").get()).toEqual({n: 1})
  })

  it('ignores broken stored counts', () => {
    expect(parsePrunedCopyCounts('not json')).toEqual({})
    expect(parsePrunedCopyCounts('{"unmatched":-1,"existing":3}')).toEqual({existing: 3})
  })
})
