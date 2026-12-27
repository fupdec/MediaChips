// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../../db/testUtils/createTestDb'
import {createMediaRepository} from '../../db/repositories/media'
import type {ApiDb} from '../../types/db'
import type {SourceReadAdapter} from './adapter'
import {
  dismissSourceRootSuggestion, listSourceRootSuggestions, refreshSourceRootSuggestions, suggestFromDiscoveryJob,
} from './sourceRootSuggest'

const CONNECTION = '11111111-1111-4111-8111-111111111111'

describe('source root suggestions', () => {
  let fixture: TestDb
  let db: ApiDb
  let localRoot: string

  beforeEach(() => {
    fixture = createTestDb('source-suggest')
    db = {...fixture}
    fixture.sqlite.exec(`INSERT INTO mediaTypes (id, type, name, createdAt, updatedAt) VALUES (1, 'video', 'Videos', '2026', '2026')`)
    fixture.sqlite.prepare(`INSERT INTO sourceConnections (id, provider, config, credentialRef, createdAt) VALUES (?, 'nas', '{}', 'cred', '2026')`).run(CONNECTION)
    localRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-suggest-'))
  })
  afterEach(() => {
    closeTestDb(fixture)
    fs.rmSync(localRoot, {recursive: true, force: true})
  })

  const addLocal = (name: string, bytes: string) => {
    const filename = path.join(localRoot, name)
    fs.writeFileSync(filename, bytes)
    return createMediaRepository(db.drizzle).create({
      path: filename, name, filesize: fs.statSync(filename).size, mediaTypeId: 1,
    })
  }

  const remoteAdapter = (files: Array<{name: string; size: number}>): SourceReadAdapter => ({
    async list() {
      return {entries: files.map(file => ({name: file.name, resourceKey: file.name, isDirectory: false, size: file.size, version: '1'}))}
    },
    close() {},
  } as unknown as SourceReadAdapter)

  it('suggests mapping when a new source already holds many matching files', async () => {
    const files = Array.from({length: 10}, (_, index) => {
      const name = `clip-${index}.mp4`
      addLocal(name, `contents-${index}-xxxxxxxxxx`)
      return {name, size: fs.statSync(path.join(localRoot, name)).size}
    })
    const suggestions = await refreshSourceRootSuggestions(db, new AbortController().signal, {
      connectionId: CONNECTION,
      openRemote: async () => remoteAdapter(files),
    })
    expect(suggestions).toHaveLength(1)
    expect(suggestions[0]).toMatchObject({matchCount: 10, state: 'pending'})
    expect(suggestions[0].left.rootKey).toBe(localRoot)
    expect(suggestions[0].right.connectionId).toBe(CONNECTION)
  })

  it('does not suggest a handful of coincidental matches and remembers a dismissal', async () => {
    const files = Array.from({length: 3}, (_, index) => {
      const name = `clip-${index}.mp4`
      addLocal(name, `contents-${index}-xxxxxxxxxx`)
      return {name, size: fs.statSync(path.join(localRoot, name)).size}
    })
    expect(await refreshSourceRootSuggestions(db, new AbortController().signal, {
      connectionId: CONNECTION, openRemote: async () => remoteAdapter(files),
    })).toEqual([])

    const many = Array.from({length: 10}, (_, index) => {
      const name = `film-${index}.mp4`
      addLocal(name, `movie-${index}-yyyyyyyyyy`)
      return {name, size: fs.statSync(path.join(localRoot, name)).size}
    })
    const [suggestion] = await refreshSourceRootSuggestions(db, new AbortController().signal, {
      connectionId: CONNECTION, openRemote: async () => remoteAdapter(many),
    })
    dismissSourceRootSuggestion(db, suggestion.id)
    expect(listSourceRootSuggestions(db)).toEqual([])
    expect(await refreshSourceRootSuggestions(db, new AbortController().signal, {
      connectionId: CONNECTION, openRemote: async () => remoteAdapter(many),
    })).toEqual([])
  })

  it('stops looking for matching sources when the request is aborted', async () => {
    const files = Array.from({length: 10}, (_, index) => {
      const name = `clip-${index}.mp4`
      addLocal(name, `contents-${index}-xxxxxxxxxx`)
      return {name, size: fs.statSync(path.join(localRoot, name)).size}
    })
    const controller = new AbortController()
    await expect(refreshSourceRootSuggestions(db, controller.signal, {
      connectionId: CONNECTION,
      openRemote: async () => {
        controller.abort()
        return remoteAdapter(files)
      },
    })).rejects.toThrow()
    expect(listSourceRootSuggestions(db)).toEqual([])
  })

  it('suggests mapping after a copy check finds many files of another folder', () => {
    const other = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-suggest-other-'))
    try {
      const items = Array.from({length: 10}, (_, index) => {
        const name = `clip-${index}.mp4`
        const card = addLocal(name, `contents-${index}-xxxxxxxxxx`)
        const copy = path.join(other, name)
        fs.writeFileSync(copy, `contents-${index}-xxxxxxxxxx`)
        return {path: copy, size: fs.statSync(copy).size, mediaId: card.id, state: 'proposed'}
      })
      const suggestions = suggestFromDiscoveryJob(db, {roots: [{key: other}]}, items)
      expect(suggestions).toHaveLength(1)
      expect(suggestions[0].matchCount).toBe(10)
    } finally {
      fs.rmSync(other, {recursive: true, force: true})
    }
  })
})
