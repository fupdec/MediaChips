// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {createTestDb, closeTestDb, type TestDb} from '../db/testUtils/createTestDb'
import {createMediaRepository} from '../db/repositories/media'
import type {ApiDb} from '../types/db'
import {confirmMergeProposal, dismissMergeProposal, listMergeProposals, recordMergeProposal} from './mediaMergeProposal'
import {copyCandidates} from './mediaSources/copies'

describe('media merge proposals', () => {
  let fixture: TestDb, db: ApiDb, directory: string
  const card = (name: string) => {
    const filename = path.join(directory, name)
    fs.writeFileSync(filename, 'the same media contents')
    return createMediaRepository(db.drizzle).create({
      path: filename, name, filesize: fs.statSync(filename).size, mediaTypeId: 1, rating: name === 'keep.mp4' ? 5 : 1,
    })
  }
  beforeEach(() => {
    fixture = createTestDb('merge-proposal'); db = {...fixture}
    directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-merge-'))
    fixture.sqlite.exec("INSERT INTO mediaTypes (id,type,name,createdAt,updatedAt) VALUES (1,'video','Videos','2026','2026')")
  })
  afterEach(() => {
    closeTestDb(fixture); fs.rmSync(directory, {recursive: true, force: true})
  })

  it('records a proposal and does not merge until confirmation', async () => {
    const a = card('keep.mp4'), b = card('other.mp4')
    recordMergeProposal(db, [a.id, b.id])
    const [proposal] = listMergeProposals(db)
    expect(proposal.cardIds.sort()).toEqual([a.id, b.id].sort())
    expect(createMediaRepository(db.drizzle).findById(a.id)).toBeDefined()
    expect(createMediaRepository(db.drizzle).findById(b.id)).toBeDefined()
    dismissMergeProposal(db, proposal.id)
    expect(listMergeProposals(db)).toEqual([])
    expect(createMediaRepository(db.drizzle).findById(a.id)).toBeDefined()
    expect(createMediaRepository(db.drizzle).findById(b.id)).toBeDefined()
  })

  it('keeps both files as copies of the surviving card after confirmation', async () => {
    const a = card('keep.mp4'), b = card('other.mp4')
    const id = recordMergeProposal(db, [a.id, b.id])!
    await confirmMergeProposal(db, id, a.id)
    expect(createMediaRepository(db.drizzle).findById(b.id)).toBeUndefined()
    expect(copyCandidates(db, a.id).map(row => row.path).sort()).toEqual([a.path, b.path].sort())
    expect(fs.existsSync(a.path)).toBe(true)
    expect(fs.existsSync(b.path)).toBe(true)
  })
})
