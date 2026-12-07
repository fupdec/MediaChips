/**
 * @vitest-environment node
 */
import { afterEach, describe, expect, it, vi } from 'vitest'
import fs from 'fs'
import os from 'os'
import path from 'path'
import archiver from 'archiver'
import {
  checkFilesExist,
  CHECK_FILES_EXIST_CONCURRENCY,
  isMediaVolumeResponsive,
  MAX_BATCH_SIZE,
  setVolumeAccessForTests,
} from './checkFilesExist'
import { buildVirtualZipPath } from './zipGallery'

async function writeZip(zipPath: string, files: Record<string, Buffer | string>) {
  await fs.promises.mkdir(path.dirname(zipPath), { recursive: true })
  const output = fs.createWriteStream(zipPath)
  const archive = archiver('zip', { zlib: { level: 1 } })
  const done = new Promise<void>((resolve, reject) => {
    output.on('close', () => resolve())
    output.on('error', reject)
    archive.on('error', reject)
  })
  archive.pipe(output)
  for (const [name, content] of Object.entries(files)) {
    archive.append(typeof content === 'string' ? Buffer.from(content) : content, { name })
  }
  await archive.finalize()
  await done
}

describe('checkFilesExist', () => {
  it('returns existence map for unique paths', async () => {
    const results = await checkFilesExist([
      __filename,
      __filename,
      '/definitely-missing-file-12345.tmp',
    ])

    expect(results[__filename]).toBe(true)
    expect(results['/definitely-missing-file-12345.tmp']).toBe(false)
    expect(Object.keys(results)).toHaveLength(2)
  })

  it('detects virtual zip entry existence', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-check-zip-'))
    try {
      const zipPath = path.join(tempDir, 'g.zip')
      await writeZip(zipPath, { 'a.jpg': 'x' })
      const virtual = buildVirtualZipPath(zipPath, 'a.jpg')
      const missing = buildVirtualZipPath(zipPath, 'missing.jpg')
      const folderBang = path.join(tempDir, 'Back Out Again!', 'photo.jpg')
      await fs.promises.mkdir(path.dirname(folderBang), { recursive: true })
      await fs.promises.writeFile(folderBang, 'y')

      const results = await checkFilesExist([virtual, missing, folderBang])
      expect(results[virtual]).toBe(true)
      expect(results[missing]).toBe(false)
      expect(results[folderBang]).toBe(true)
    } finally {
      fs.rmSync(tempDir, { recursive: true, force: true })
    }
  })

  it('exports bounded concurrency for grid existence checks', () => {
    expect(CHECK_FILES_EXIST_CONCURRENCY).toBe(4)
    expect(MAX_BATCH_SIZE).toBe(100)
  })

  describe('drive / share roots', () => {
    afterEach(() => setVolumeAccessForTests(null))

    it('marks every file on an unavailable drive missing with one probe', async () => {
      const probe = vi.fn(async () => false)
      setVolumeAccessForTests(probe)
      const paths = Array.from({length: 30}, (_, i) => `/Volumes/Gone/media/${i}.jpg`)

      const results = await checkFilesExist(paths)

      expect(probe).toHaveBeenCalledTimes(1)
      expect(probe).toHaveBeenCalledWith('/Volumes/Gone')
      expect(paths.every((p) => results[p] === false)).toBe(true)
    })

    it('reuses the drive answer across batches and checks files on available drives', async () => {
      const probe = vi.fn(async (root: string) => root === '/Volumes/Here')
      setVolumeAccessForTests(probe)

      const first = await checkFilesExist(['/Volumes/Here/missing-a.jpg', '/Volumes/Gone/a.jpg'])
      await checkFilesExist(['/Volumes/Here/missing-b.jpg', '/Volumes/Gone/b.jpg'])

      // Available drive: the file itself is still checked (and is missing here).
      expect(first['/Volumes/Here/missing-a.jpg']).toBe(false)
      expect(first['/Volumes/Gone/a.jpg']).toBe(false)
      expect(probe).toHaveBeenCalledTimes(2)
    })

    it('does not probe a root for files on the system disk', async () => {
      const probe = vi.fn(async () => false)
      setVolumeAccessForTests(probe)

      const results = await checkFilesExist([__filename])

      expect(results[__filename]).toBe(true)
      expect(probe).not.toHaveBeenCalled()
    })

    it('treats a drive that does not answer in time as unavailable, then reuses its late answer', async () => {
      let answer!: (available: boolean) => void
      const probe = vi.fn(() => new Promise<boolean>((resolve) => { answer = resolve }))
      setVolumeAccessForTests(probe)

      expect(await isMediaVolumeResponsive('/Volumes/Sleepy/a.mp4', 10)).toBe(false)
      expect(await isMediaVolumeResponsive('/Volumes/Sleepy/b.mp4', 10)).toBe(false)
      expect(probe).toHaveBeenCalledTimes(1)

      answer(true)
      await vi.waitFor(async () => expect(await isMediaVolumeResponsive('/Volumes/Sleepy/c.mp4', 10)).toBe(true))
      expect(probe).toHaveBeenCalledTimes(1)
      expect(await isMediaVolumeResponsive(__filename, 10)).toBe(true)
    })
  })
})
