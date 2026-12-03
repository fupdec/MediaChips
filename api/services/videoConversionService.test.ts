import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {afterEach, describe, expect, it, vi} from 'vitest'
import type {ApiDb} from '../types/db'
import {getVideoConversionJob, startVideoConversion} from './videoConversionService'

const updates = vi.hoisted(() => [] as Array<{path: string; sourceExisted: boolean}>)
const state = vi.hoisted(() => ({source: ''}))

vi.mock('../utils/ffmpeg', () => ({
  convertVideoFile: async (_source: string, target: string) => { fs.writeFileSync(target, 'converted') },
  ffprobe: async () => ({streams: [{codec_type: 'video', codec_name: 'h264', height: 720}], format: {format_name: 'mov,mp4', duration: '10'}}),
  resolveFfprobeDuration: async () => 10,
}))
vi.mock('../db/repositories/media', () => ({
  createMediaRepository: () => ({
    updateById: (_id: number, fields: {path: string}) => {
      updates.push({path: fields.path, sourceExisted: fs.existsSync(state.source)})
    },
  }),
}))
vi.mock('./mediaCacheInvalidation', () => ({invalidateMediaDerivedCaches: () => {}}))


const dirs: string[] = []
afterEach(() => {
  vi.restoreAllMocks()
  updates.splice(0)
  for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true})
})

function setup() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-convert-'))
  dirs.push(dir)
  state.source = path.join(dir, 'movie.avi')
  fs.writeFileSync(state.source, 'original')
  return {dir, destination: path.join(dir, 'out')}
}

async function convert(destination: string) {
  const job = startVideoConversion({drizzle: {}} as unknown as ApiDb, [{id: 7, path: state.source}],
    {codec: 'h264', resolution: 'original', quality: 'balanced', destination, deleteOriginal: true})
  await vi.waitFor(() => expect(getVideoConversionJob(job.id)?.status).toBe('done'))
  return job.items[0]
}

describe('video conversion with "delete original"', () => {
  it('points the card at the converted file before the original is deleted', async () => {
    const {destination} = setup()
    const item = await convert(destination)
    expect(item.status).toBe('done')
    expect(updates).toEqual([{path: path.join(destination, 'movie_H264.mp4'), sourceExisted: true}])
    expect(fs.existsSync(state.source)).toBe(false)
    expect(fs.readFileSync(path.join(destination, 'movie_H264.mp4'), 'utf8')).toBe('converted')
    expect(fs.readdirSync(destination)).toEqual(['movie_H264.mp4'])
  })

  it('points the card back at the original when it cannot be deleted', async () => {
    const {destination} = setup()
    const unlink = fs.unlinkSync
    vi.spyOn(fs, 'unlinkSync').mockImplementation((target) => {
      if (target === state.source) throw Object.assign(new Error('busy'), {code: 'EBUSY'})
      return unlink(target)
    })
    const item = await convert(destination)
    expect(item.warning).toBe('Converted, but original could not be deleted')
    expect(updates.map(update => update.path)).toEqual([path.join(destination, 'movie_H264.mp4'), state.source])
    expect(fs.existsSync(state.source)).toBe(true)
  })
})
