import {mkdtemp, rm, symlink, writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {afterEach, describe, expect, it} from 'vitest'
import {listSubtitleTracks, readSubtitleFile} from './subtitles'

const directories: string[] = []
afterEach(async () => {
  await Promise.all(directories.splice(0).map(directory => rm(directory, {recursive: true, force: true})))
})

async function createFolder(files: Record<string, string | Buffer>) {
  const directory = await mkdtemp(path.join(tmpdir(), 'subs-'))
  directories.push(directory)
  for (const [name, content] of Object.entries(files)) await writeFile(path.join(directory, name), content)
  return directory
}

describe('subtitle files next to a video', () => {
  it('lists only matching sidecars, exact name first', async () => {
    const directory = await createFolder({
      'Movie.mkv': 'video', 'Movie.ru.srt': '1', 'Movie.srt': '2', 'Other.srt': '3', 'Movie.txt': '4',
    })
    const tracks = await listSubtitleTracks(path.join(directory, 'Movie.mkv'))
    expect(tracks.map(track => track.name)).toEqual(['Movie.srt', 'Movie.ru.srt'])
  })

  it('returns nothing for a missing folder', async () => {
    expect(await listSubtitleTracks('/definitely/not/here/Movie.mkv')).toEqual([])
  })

  it('reads a listed track and refuses everything else', async () => {
    const directory = await createFolder({'Movie.mkv': 'v', 'Movie.srt': '1\n00:00:01,000 --> 00:00:02,000\nHi\n', 'secret.srt': 'x'})
    const video = path.join(directory, 'Movie.mkv')
    expect(await readSubtitleFile(video, 'Movie.srt')).toMatchObject({name: 'Movie.srt', format: 'srt'})
    expect(await readSubtitleFile(video, 'secret.srt')).toBeNull()
    expect(await readSubtitleFile(video, '../Movie.srt')).toBeNull()
    expect(await readSubtitleFile(video, path.join(directory, 'Movie.srt'))).toBeNull()
  })

  it('does not follow symlinks out of the folder', async () => {
    const outside = await createFolder({'target.txt': 'secret'})
    const directory = await createFolder({'Movie.mkv': 'v'})
    await symlink(path.join(outside, 'target.txt'), path.join(directory, 'Movie.srt'))
    expect(await readSubtitleFile(path.join(directory, 'Movie.mkv'), 'Movie.srt')).toBeNull()
  })
})
