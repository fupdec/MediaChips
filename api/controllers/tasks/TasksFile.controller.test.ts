/**
 * @vitest-environment node
 */
import path from 'path'
import {beforeEach, describe, expect, it, vi} from 'vitest'
import type {ApiRequest, ApiResponse} from '../../types/http'

const {collectFilesWithZipGalleries} = vi.hoisted(() => ({
  collectFilesWithZipGalleries: vi.fn(),
}))

vi.mock('../../services/browseOperations', () => ({
  checkAccess: async (entryPath: string) => ({resolved: entryPath, physical: entryPath}),
}))

vi.mock('../../services/libraryPathCheck', () => ({
  createLibraryPathCheck: () => (filePath: string) => filePath.includes(`${path.sep}library${path.sep}`) || filePath.includes('/library/'),
}))

vi.mock('../../services/servePathAccess', () => ({
  isLibraryOrBrowsablePath: (filePath: string) => filePath.includes('library') || filePath.includes('downloads'),
}))

vi.mock('../../services/zipGallery', () => ({
  collectFilesWithZipGalleries,
  isVirtualZipPath: () => false,
  zipEntryExists: vi.fn(),
}))

vi.mock('../../services/contentHash', () => ({
  resolveExistingPath: vi.fn(),
}))

vi.mock('../../services/checkFilesExist', () => ({
  checkFilesExist: vi.fn(),
}))

vi.mock('../../services/localAssetCleanup', () => ({
  unlinkResolvedPath: vi.fn(),
}))

vi.mock('../../../app/tasks/moveFile', () => ({
  moveFile: vi.fn(),
  prepareRename: vi.fn(),
  checkRenameDiskSpace: vi.fn(),
}))

vi.mock('../../db/repositories/marks', () => ({
  createMarksRepository: () => ({findAllForVideo: vi.fn(() => [])}),
}))

vi.mock('../../services/markChaptersForPath', () => ({
  marksToChapters: vi.fn(() => []),
  resolveMarkChaptersForPath: vi.fn(() => ({chapters: []})),
}))

vi.mock('../../services/externalPlayerLaunch', () => ({
  ExternalPlayerError: class ExternalPlayerError extends Error {
    code: string
    constructor(message: string, code: string) {
      super(message)
      this.code = code
    }
  },
  launchExternalPlayer: vi.fn(),
}))

vi.mock('../../services/openPathInFileManager', () => ({
  openPathInFileManager: vi.fn(async () => undefined),
  shouldUseOsOpenCommands: () => true,
}))

import {moveFile, prepareRename} from '../../../app/tasks/moveFile'
import {openPathInFileManager} from '../../services/openPathInFileManager'
import createTasksFileController, {compileFileListFilter} from './TasksFile.controller'

function createResponse() {
  const res = {
    statusCode: 200,
    body: undefined as unknown,
    status(code: number) {
      this.statusCode = code
      return this
    },
    send(payload: unknown) {
      this.body = payload
      return this
    },
    sendStatus(code: number) {
      this.statusCode = code
      return this
    },
    json(payload: unknown) {
      this.body = payload
      return this
    },
  }
  return res as typeof res & ApiResponse
}

describe('compileFileListFilter', () => {
  it('accepts the combined media picker filter including comics', () => {
    const extensions = 'avi,3gp,f4v,flv,m4v,mkv,mod,mov,mp4,mpeg,mpg,mts,rm,rmvb,swf,ts,vob,webm,wmv,yuv,jpg,jpeg,bmp,png,webp,gif,tiff,tif,heic,avif,svg,mp3,m4a,wav,flac,ogg,aac,opus,wma,txt,doc,pdf,html,cbz,cbr,cb7,cbt'
    const source = '.' + extensions.split(',').join('$|.') + '$'
    expect(source.length).toBeGreaterThan(200)
    const filter = compileFileListFilter(JSON.stringify(source))
    for (const ext of ['cbz', 'cbr', 'cb7', 'cbt', 'jpg', 'mp4']) {
      expect(filter.test('/tmp/book.' + ext)).toBe(true)
    }
    expect(filter.test('/tmp/bookcbz')).toBe(false)
    expect(filter.test('/tmp/book.cbz.tmp')).toBe(false)
  })

  it('still rejects oversized arbitrary patterns and nested repetition', () => {
    for (const source of ['.cbz$|.' + 'a'.repeat(201) + '.*$', '.(a+)+$']) {
      expect(() => compileFileListFilter(JSON.stringify(source))).toThrow('Invalid file filter')
    }
  })
})

describe('TasksFileController getFileList errors', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('maps not directory failures through sendControllerError', async () => {
    collectFilesWithZipGalleries.mockRejectedValueOnce(new Error('not directory'))
    const controller = createTasksFileController({
      db: {drizzle: {}} as never,
    } as never)

    const res = createResponse()
    await controller.getFileList(
      {
        body: {
          path: '/tmp',
          filter: JSON.stringify('.*'),
          excluded: [],
        },
      } as ApiRequest,
      res,
    )

    expect(res.statusCode).toBe(400)
    expect(res.body).toEqual({message: 'not directory'})
  })
})

describe('TasksFileController openPath', () => {
  const controller = createTasksFileController({db: {drizzle: {}} as never} as never)
  const open = async (target: string) => {
    const res = createResponse()
    await controller.openPath({body: {path: target}} as ApiRequest, res)
    return res
  }

  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('opens media with its default app', async () => {
    const target = path.resolve('/library/clip.mp4')
    expect((await open(target)).statusCode).toBe(200)
    expect(openPathInFileManager).toHaveBeenCalledWith(target, {revealInFolder: false})
  })

  it('shows a program in its folder instead of launching it', async () => {
    const target = path.resolve('/downloads/install.command')
    expect((await open(target)).statusCode).toBe(200)
    expect(openPathInFileManager).toHaveBeenCalledWith(target, {revealInFolder: true})
  })

  it('refuses a value the OS command could read as an option', async () => {
    expect((await open('-aTerminal')).statusCode).toBe(400)
    expect(openPathInFileManager).not.toHaveBeenCalled()
  })
})

describe('TasksFileController renameFile', () => {
  it('does not touch files outside the library', async () => {
    vi.clearAllMocks()
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    const controller = createTasksFileController({db: {drizzle: {}} as never} as never)
    const res = createResponse()
    await controller.renameFile({
      body: {old_path: path.resolve('/home/me/notes.txt'), new_path: path.resolve('/home/me/notes.jpg')},
    } as ApiRequest, res)

    expect(res.statusCode).toBe(400)
    expect(res.body).toMatchObject({code: 'ACCESS_DENIED'})
    expect(prepareRename).not.toHaveBeenCalled()
    expect(moveFile).not.toHaveBeenCalled()
  })
})
