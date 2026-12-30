// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import {createVolumeLister, isVolumePath, listWindowsVolumes, joinMount, matchVolumeForPath, pathIsInside, readLocalVolume, relativeToMount, remapUnderMount} from './localVolumeIdentity'

describe('local volume identity', () => {
  const dirs: string[] = []
  afterEach(() => { for (const dir of dirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true}) })

  it('uses one Windows inventory for all letters and handles a single JSON object', async () => {
    const disk = {DriveLetter: 'D', UniqueId: 'disk', FileSystemLabel: 'Movies'}
    let calls = 0
    const volumes = await listWindowsVolumes(async (command, args) => {
      calls++
      expect(command).toBe('powershell.exe')
      expect(args.join(' ')).not.toContain('-DriveLetter')
      return JSON.stringify([disk, {...disk, DriveLetter: 'E', UniqueId: 'other'}, {...disk, DriveLetter: null}])
    })
    expect(calls).toBe(1)
    expect(volumes.map(v => v.mountPath)).toEqual(['D:\\', 'E:\\'])
    expect(await listWindowsVolumes(async () => JSON.stringify(disk))).toEqual([volumes[0]])
    expect(isVolumePath('\\\\server\\share\\video.mp4')).toBe(false)
    expect(isVolumePath('//server/share/video.mp4')).toBe(false)
  })

  it('shares concurrent requests, caches across polls and discards stale letters on failure', async () => {
    let time = 0, calls = 0
    const list = createVolumeLister(async () => {
      if (++calls === 2) throw new Error('unavailable')
      return [{id: 'disk', mountPath: '/disk'}]
    }, () => time)
    await Promise.all([list(), list(), list()])
    time += 5000
    expect(await list()).toHaveLength(1)
    expect(calls).toBe(1)
    time += 60_000
    expect(await list()).toEqual([])
    expect(await list()).toEqual([])
    expect(calls).toBe(2)
    time += 60_000
    expect(await list()).toHaveLength(1)
  })

  it('keeps relative paths stable when rewriting a mount prefix', () => {
    expect(pathIsInside('/Volumes/Backup/Movies/a.mp4', '/Volumes/Backup')).toBe(true)
    expect(pathIsInside('/Volumes/Backup2/a.mp4', '/Volumes/Backup')).toBe(false)
    expect(relativeToMount('/Volumes/Backup/Movies/a.mp4', '/Volumes/Backup')).toBe(path.join('Movies', 'a.mp4'))
    expect(remapUnderMount('/Volumes/Backup/Movies/a.mp4', '/Volumes/Backup', '/Volumes/Backup 1'))
      .toBe(path.join('/Volumes/Backup 1', 'Movies', 'a.mp4'))
    expect(joinMount('/mnt/disk', 'Movies/a.mp4')).toBe(path.normalize('/mnt/disk/Movies/a.mp4'))
    expect(matchVolumeForPath('/mnt/disk/Movies/a.mp4', [
      {id: 'root', mountPath: '/'},
      {id: 'disk', mountPath: '/mnt/disk'},
    ])?.id).toBe('disk')
  })

  it('reads a persistent id for a temporary directory on the current volume', async () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-volume-id-'))
    dirs.push(directory)
    const first = await readLocalVolume(directory)
    const second = await readLocalVolume(directory)
    if (!first) {
      // Some CI images cannot resolve a volume UUID; remount tests inject an id instead.
      expect(second).toBeNull()
      return
    }
    expect(first.id).toBeTruthy()
    expect(second?.id).toBe(first.id)
    expect(pathIsInside(directory, first.mountPath)).toBe(true)
  })
})
