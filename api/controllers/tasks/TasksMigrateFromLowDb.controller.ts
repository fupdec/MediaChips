import type { ApiDb, AnyRecord } from '../../types/db'
import {projectPath} from '../../../shared/projectRoot'
import type {
  LowDbImportObject,
  OldIdMapping,
} from '../../types/migration'
import type { ApiRequest, ApiResponse } from '../../types/http'
import { apiErrorMessage, sendAsClientError, sendOk } from '../../types/errors'
import fs from 'fs'
import type {Readable} from 'stream'
import fse from 'fs-extra'
import path from 'path'
import { rimraf } from 'rimraf'
import StreamZip from 'node-stream-zip'
import archiver from 'archiver'
import { serializeCountries } from '../../utils/country'
import {
  closeActiveConnection,
  createDrizzleClient,
  setActiveConnection,
} from '../../db'
import { resetDatabaseAndRunMigrations } from '../../db/migrationRunner'
import {snapshotBeforeRisk} from '../../services/librarySnapshots'
import { importLowDbData } from '../../services/lowDbImport'

function asLegacyString(value: unknown): string {
  return String(value ?? '')
}

function asLegacyRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? value as Record<string, unknown> : {}
}

function readJsonFile<T = unknown>(filePath: string): T {
  return JSON.parse(fs.readFileSync(filePath, 'utf8')) as T
}

/** The files the import reads; a missing or broken one stops it before anything is deleted. */
export const LOWDB_BACKUP_FILES = ['databases/dbv.json', 'databases/dbpl.json', 'databases/dbm.json', 'databases/meta.json', 'dbs.json'] as const

export function assertLowDbBackupReadable(extracted: string): void {
  for (const name of LOWDB_BACKUP_FILES) {
    try {
      readJsonFile(path.join(extracted, name))
    } catch (error) {
      throw Object.assign(new Error(`The backup is incomplete or damaged (${name}): ${error instanceof Error ? error.message : String(error)}`), {cause: error})
    }
  }
}

function asLegacyArray(value: unknown): AnyRecord[] {
  return Array.isArray(value) ? value as AnyRecord[] : []
}

function asLegacyIsoTimestamp(value: unknown): string {
  const raw = asLegacyString(value)
  const date = new Date(raw)
  if (!raw || Number.isNaN(date.getTime())) {
    return new Date().toISOString().replace('T', ' ').replace('Z', ' +00:00')
  }
  return date.toISOString().replace('T', ' ').replace('Z', ' +00:00')
}

function asLegacyOldId(value: unknown): string | null {
  if (value == null || value === '') return null
  if (typeof value === 'number' && Number.isFinite(value)) {
    return Number.isInteger(value) ? String(value) : String(value)
  }
  const raw = String(value)
  return /^\d+\.0+$/.test(raw) ? String(Number.parseInt(raw, 10)) : raw
}

export default function (db: ApiDb) {
  const getDbPath = () => db.path!
  const pathApp = process.app_folder
  let pathUserData;
  if (!pathApp) {
    pathUserData = projectPath('userfiles')
  } else {
    pathUserData = path.join(pathApp, 'userfiles')
  }

  const rmrf = (folder: string) => rimraf(folder)

  // ДЛЯ ПОДДЕРЖКИ СТАРОЙ ВЕРСИИ ПРИЛОЖЕНИЯ (<= 0.11.3)
  const checkDataForMigrateFromLowDb = async (req: ApiRequest, res: ApiResponse) => {
    const pathSettings = path.join(pathUserData, 'dbs.json')
    const isSettingsExists = fs.existsSync(pathSettings)
    if (isSettingsExists) {
      sendOk(res)
    } else {
      res.sendStatus(400)
    }
  }

  const cleanDataLowDb = async (req: ApiRequest, res: ApiResponse) => {
    try {
      await rmrf(pathUserData)
      console.log('\x1b[36m%s\x1b[0m', 'Old data was cleared successfully.', 'color: #bada55');
      sendOk(res, 'deleted')
    } catch (err) {
      console.error(err)
      sendAsClientError(res, err, 'Failed to clear legacy LowDB data')
    }
  }

  const createBackupLowDb = async (req: ApiRequest, res: ApiResponse) => {
    const currentdate = new Date(),
      date = currentdate.getDate(),
      month = currentdate.getMonth() + 1,
      hours = currentdate.getHours(),
      mins = currentdate.getMinutes(),
      secs = currentdate.getSeconds(),
      backupName = currentdate.getFullYear() + "." +
        (month > 9 ? month : '0' + month) + "." +
        (date > 9 ? date : '0' + date) + " " +
        (hours > 9 ? hours : '0' + hours) + "-" +
        (mins > 9 ? mins : '0' + mins) + "-" +
        (secs > 9 ? secs : '0' + secs),
      currentDB = path.join(pathUserData, "/databases/"),
      currentFiles = path.join(pathUserData, "/media/"),
      settings = path.join(pathUserData, "dbs.json");
    // console.log('found data from v0.11.3 or older')
    // console.log('backup creation started')
    const pathBackup = path.join(getDbPath(), "/backups/" + backupName + ".zip")
    const output = fs.createWriteStream(pathBackup);
    const archive = archiver('zip')
    console.log('Archive initialized.')
    // The archive and the output file can both fail, and a late 'close' can follow an error: answer once.
    let answered = false
    // A destroyed archive never finishes, so the handler must stop waiting for it once a failure was reported.
    let stopWaiting!: () => void
    const failed = new Promise<void>(resolve => { stopWaiting = resolve })
    const fail = (err: unknown, message: string) => {
      stopWaiting()
      if (answered) return
      answered = true
      console.error(err)
      sendAsClientError(res, err, message)
    }
    output.on("close", async () => {
      if (answered) return
      console.log('\x1b[36m%s\x1b[0m', 'archive had created successfully.', 'color: #bada55');
      if (req.body.is_copy_backups) {
        const pathBackupsOld = path.join(pathUserData, 'backups')
        const pathBackupsNew = path.join(getDbPath(), 'backups')

        if (fs.existsSync(pathUserData)) {
          try {
            fse.copySync(pathBackupsOld, pathBackupsNew, {overwrite: false})
            console.log('\x1b[36m%s\x1b[0m', 'Backups copied successfully.', 'color: #bada55');
          } catch (err) {
            fail(err, 'Failed to copy legacy backups')
            return
          }
        }
      }

      // Keep legacy userfiles until migrateFromLowDb succeeds so a failed restore can be retried.
      answered = true
      sendOk(res, backupName)
    });
    // Without a listener a failed write (missing folder, full disk) is an uncaught exception that takes the server down.
    output.on("error", (err: unknown) => {
      // archiver's typings omit the stream methods it inherits.
      (archive as unknown as Readable).destroy()
      fail(err, 'Failed to write LowDB backup archive')
    });
    archive.on("error", (err: unknown) => {
      output.destroy()
      fail(err, 'Failed to create LowDB backup archive')
    });
    archive.pipe(output);
    archive.directory(currentDB, "databases");
    archive.directory(currentFiles, "media", entry => {
      const secret = entry.name.split(/[\\/]/).some(part =>
        /^(?:nas-secrets|.*\.vault|master\.key|(?:drive-oauth-)?tokens\.json|[a-f0-9-]{36}\.enc)$/i.test(part))
      return secret ? false : entry
    });
    archive.file(settings, {name: "dbs.json"});
    await Promise.race([archive.finalize(), failed]);
  }

  // importing old database from JSON
  const migrateFromLowDb = async function (backupPath: string) {
    const tempPath = path.join(getDbPath(), 'temp')
    if (fs.existsSync(tempPath)) {
      await rmrf(tempPath)
      fs.mkdirSync(tempPath)
    } else {
      fs.mkdirSync(tempPath)
    }

    const ext = path.extname(backupPath)
    if (!fs.existsSync(backupPath) || ext !== '.zip') {
      console.error('backup path does not exist')
      throw new Error('Invalid path or file does not exist')
    }

    const zip = new StreamZip.async({
      file: backupPath
    })

    try {
      await zip.extract(null, tempPath)
      // Everything the import reads must be there and parse before the current pictures are removed.
      assertLowDbBackupReadable(tempPath)
    } catch (error) {
      await rmrf(tempPath)
      throw error
    } finally {
      await zip.close()
    }
    console.log('\x1b[36m%s\x1b[0m', 'Archive with backup had extracted successfully.', 'color: #bada55');
    await snapshotBeforeRisk(getDbPath(), 'reset')

    // очищаем папки с картинками новой БД
    const path_media_new = path.join(getDbPath(), 'media')
    const path_meta_new = path.join(getDbPath(), 'meta')
    await rmrf(path_media_new)
    await rmrf(path_meta_new)
    console.log('Current folders with media files had deleted.');

    // создаем заново все каталоги
    const createDefaultFoldersForDb = async () => {
      let userDirs: string[] = []
      const mediaPath = path.join(getDbPath(), 'media')
      const metaPath = path.join(getDbPath(), 'meta')
      const backupsPath = path.join(getDbPath(), 'backups')
      const videoPath = path.join(mediaPath, 'videos')
      const imagePath = path.join(mediaPath, 'images')
      const audioPath = path.join(mediaPath, 'audios')
      const textPath = path.join(mediaPath, 'texts')
      const videoDirs = ['thumbs', 'marks', 'grids'].map((dirName: string) => (
        path.join(videoPath, dirName)
      ))
      userDirs = [...userDirs, ...[getDbPath(), mediaPath, metaPath, backupsPath]]
      userDirs = [...userDirs, ...[videoPath, imagePath, audioPath, textPath]]
      userDirs = [...userDirs, ...videoDirs]

      for (const i of userDirs) {
        if (!fs.existsSync(i))
          try {
            fs.mkdirSync(i)
          } catch (err) {
            console.log(err)
          }
      }
    }

    await createDefaultFoldersForDb();
    console.log('\x1b[36m%s\x1b[0m', 'Default folders of current database recreated.', 'color: #bada55');

    // move thumbs and meta images
    const thumbsOld = path.join(tempPath, 'media/thumbs')
    const thumbsNew = path.join(getDbPath(), 'media/videos/thumbs')
    const metaOld = path.join(tempPath, 'media/meta')
    const metaNew = path.join(getDbPath(), 'meta')

    function moveDir(from: string, to: string) {
      return new Promise<string>(async (resolve, reject) => {
        if (!fs.existsSync(from)) {
          resolve('Source directory does not exist.')
          return
        }
        try {
          // удаление необходимо, чтобы при перемещении каталога не было ошибки
          await rmrf(to)
          fs.renameSync(from, to)
          resolve('Successfully moved directory.')
        } catch (err) {
          console.log(err)
          reject(err)
        }
      })
    }

    await moveDir(thumbsOld, thumbsNew);
    console.log('\x1b[36m%s\x1b[0m', 'Thumbs of videos moved successfully.', 'color: #bada55');
    await moveDir(metaOld, metaNew);
    console.log('\x1b[36m%s\x1b[0m', 'Images of tags moved successfully.', 'color: #bada55');

    function createImportObject(): Promise<LowDbImportObject> {
      return new Promise((resolve) => {
        const Videos = readJsonFile(path.join(tempPath, 'databases', 'dbv.json')) as AnyRecord
        const Playlists = readJsonFile(path.join(tempPath, 'databases', 'dbpl.json')) as AnyRecord
        const Marks = readJsonFile(path.join(tempPath, 'databases', 'dbm.json')) as AnyRecord
        const Meta = readJsonFile(path.join(tempPath, 'databases', 'meta.json')) as AnyRecord
        const Settings = readJsonFile(path.join(tempPath, 'dbs.json')) as AnyRecord

        const obj: LowDbImportObject = {
          meta: [],
          tags: [],
          videos: [],
          videoMetadata: [],
          playlists: [],
          marks: [],
          onlyMeta: [],
          metaInTags: [],
          pinnedMeta: [],
          settings: Settings,
          watchedFolders: []
        }
        obj.videos = asLegacyArray(Videos.videos).map((i: AnyRecord) => {
          const pathStr = asLegacyString(i.path)
          const baseName = pathStr ? (pathStr.split('\\').pop()?.split('/').pop() ?? '') : ''
          return {
            oldId: asLegacyOldId(i.id),
            path: i.path,
            basename: baseName,
            name: baseName.replace(/\.[^/.]+$/, ''),
            ext: pathStr ? `.${pathStr.split('.').pop()}` : '',
            filesize: i.size,
            rating: i.rating || 0,
            favorite: i.favorite || false,
            bookmark: i.bookmark || null,
            views: i.views || 0,
            mediaTypeId: 1,
            createdAt: asLegacyIsoTimestamp(i.date),
            updatedAt: asLegacyIsoTimestamp(i.edit),
          }
        })
        obj.videoMetadata = asLegacyArray(Videos.videos).map((i: AnyRecord) => {
          const resolution = asLegacyString(i.resolution)
          return {
            oldId: asLegacyOldId(i.id),
            duration: i.duration || 0,
            width: +(resolution.match(/\d*/)?.[0] || 0),
            height: +(resolution.match(/x(.*)/)?.[1] || 0),
          }
        })
        obj.playlists = asLegacyArray(Playlists.playlists).map((i: AnyRecord) => ({
          oldId: asLegacyOldId(i.id),
          name: i.name,
          favorite: i.favorite || false,
          videos: i.videos || [],
          createdAt: asLegacyIsoTimestamp(i.date),
          updatedAt: asLegacyIsoTimestamp(i.edit),
        }))
        obj.marks = asLegacyArray(Marks.markers).map((i: AnyRecord) => {
          const markType = asLegacyString(i.type).toLowerCase()
          const isFavoriteOrBookmark = ['favorite', 'bookmark'].includes(markType)
          return {
            time: i.time,
            videoId: asLegacyOldId(i.videoId) ?? i.videoId,
            text: isFavoriteOrBookmark ? i.name : null,
            type: isFavoriteOrBookmark ? markType : 'meta',
            oldTagId: isFavoriteOrBookmark ? null : asLegacyOldId(i.name) ?? i.name,
          }
        })
        // get meta
        for (const m of asLegacyArray(Meta.meta)) {
          const settings = asLegacyRecord(m.settings)
          if (m.type === 'specific') continue
          if (m.type === 'simple') {
            const sm = {
              oldId: asLegacyOldId(m.id),
              type: m.dataType,
              name: settings.name,
              icon: settings.icon || 'shape',
              hint: settings.hint || null,
              createdAt: asLegacyIsoTimestamp(m.date),
              updatedAt: asLegacyIsoTimestamp(m.edit),
              metaSetting: {
                ...{
                  "oldId": asLegacyOldId(m.id),
                  "hidden": true,
                  "parser": false,
                  "imageAspectRatio": 1,
                  "imageTypes": "main",
                  "chipLabel": false,
                  "chipOutlined": false,
                  "color": false,
                  "favorite": true,
                  "rating": false,
                  "synonyms": false,
                  "bookmark": false,
                  "country": false,
                  "career": false,
                  "scraper": false,
                  "nested": false,
                  "marks": false,
                },
                ...settings
              },
              pageSetting: m.dataType == "array" ? {
                page: 1
              } : null,
            }
            obj.meta.push(sm)
            if (m.dataType === 'array') {
              const tags = asLegacyArray(settings.items).map((i: AnyRecord) => ({
                oldId: asLegacyOldId(i.id),
                name: i.name,
              }))
              obj.tags.push({
                [String(asLegacyOldId(m.id) ?? m.id)]: tags
              })
            }
          } else if (m.type === 'complex') {
            const cm: AnyRecord = {
              oldId: asLegacyOldId(m.id),
              type: 'array',
              name: settings.name,
              icon: settings.icon || 'shape',
              hint: settings.hint || null,
              createdAt: asLegacyIsoTimestamp(m.date),
              updatedAt: asLegacyIsoTimestamp(m.edit),
            }
            const metaSettings = {...settings}
            if (metaSettings.metaInCard) {
              obj.pinnedMeta.push({
                metaId: asLegacyOldId(m.id) ?? m.id,
                pinnedMetaId: asLegacyArray(metaSettings.metaInCard).map((i: AnyRecord) => asLegacyOldId(i.id) ?? i.id),
                scraperField: asLegacyArray(metaSettings.metaInCard).map((i: AnyRecord) => i.scraperField),
              })
            }
            delete metaSettings.metaInCard
            metaSettings.oldId = asLegacyOldId(m.id)
            metaSettings.marks = metaSettings.markers
            cm.metaSetting = metaSettings
            cm.pageSetting = {
              page: 1
            }
            obj.meta.push(cm)
            const cards = asLegacyArray(Meta.cards).filter((card: AnyRecord) => card.metaId == m.id).map((i: AnyRecord) => {
              const meta = asLegacyRecord(i.meta)
              const synonyms = meta.synonyms
              return {
                oldId: asLegacyOldId(i.id),
                name: meta.name,
                synonyms: Array.isArray(synonyms) ? synonyms.join(', ') : null,
                rating: meta.rating || 0,
                favorite: meta.favorite || false,
                bookmark: meta.bookmark || null,
                country: serializeCountries(meta.country as string | string[] | null | undefined),
                color: meta.color || null,
                views: i.views || 0,
                createdAt: asLegacyIsoTimestamp(i.date),
                updatedAt: asLegacyIsoTimestamp(i.edit),
              }
            })
            for (const z of cards) {
              const card = z as AnyRecord
              for (const y in card) {
                if (typeof card[y] == 'string' && String(card[y]).length == 0) delete card[y]
                else if (card[y] === 0 || card[y] === '0') delete card[y]
                else if (card[y] === null) delete card[y]
              }
            }
              obj.tags.push({
                [String(asLegacyOldId(m.id) ?? m.id)]: cards
              })
            const metaKeys = ['name', 'synonyms', 'favorite', 'rating', 'bookmark', 'country', 'color']
            asLegacyArray(Meta.cards).filter((card: AnyRecord) => card.metaId == m.id).map((i: AnyRecord) => {
              const cardMeta = asLegacyRecord(i.meta)
              const metas = Object.fromEntries(Object.entries(cardMeta).filter(([key]) => !metaKeys.includes(key)))
              obj.metaInTags.push({
                [String(asLegacyOldId(i.id) ?? i.id)]: metas
              })
            })
          }
        }
        // get videos meta values and meta tags
        const videoKeys = ['path', 'duration', 'size', 'rating', 'favorite', 'date', 'resolution', 'edit', 'views', 'viewed', 'bookmark']
        obj.onlyMeta = asLegacyArray(Videos.videos).map((i: AnyRecord) => {
          const fields = Object.fromEntries(Object.entries(i).filter(([key]) => !videoKeys.includes(key)))
          return {
            ...fields,
            id: asLegacyOldId(i.id) ?? i.id,
          }
        })
        for (const z of obj.onlyMeta) {
          for (const y in z) {
            if (typeof z[y] == 'string' && z[y].length == 0) delete z[y]
            else if (z[y] === 0 || z[y] === '0') delete z[y]
            else if (z[y] === null) delete z[y]
          }
        }
        obj.watchedFolders = asLegacyArray(Settings.folders)
        resolve(obj)
      })
    }

    console.log('Preparing object with data from previous version of app.');
    const obj: LowDbImportObject = await createImportObject()
    console.log('\x1b[36m%s\x1b[0m', 'Object prepared successfully.', 'color: #bada55');

    // очищаем таблицы новой БД
    const dbSqlitePath = path.join(getDbPath()!, 'db.sqlite')
    await snapshotBeforeRisk(getDbPath(), 'reset')
    await resetDatabaseAndRunMigrations(dbSqlitePath, { seedDemo: false })
    console.log('Current data in tables was cleared')
    console.log('\x1b[36m%s\x1b[0m', 'Migrations applied.', 'color: #bada55');

    // restoreBackup closes the live connection so SQLite files can be replaced.
    // Re-open it before importLowDbData — the ApiDb drizzle/sqlite proxies otherwise throw.
    closeActiveConnection()
    setActiveConnection(createDrizzleClient(dbSqlitePath))

    try {
      const {mediaIds, metaIds, tagsIds} = await importLowDbData(db, obj)

      for (const id of metaIds) { // creating folders for meta images
        const folderMetaOldId = path.join(metaNew, String(id.oldId))
        const folderMetaNewId = path.join(metaNew, `${id.id}`)

        if (fs.existsSync(folderMetaOldId))
          fs.renameSync(folderMetaOldId, folderMetaNewId)
      }

      console.log('\x1b[36m%s\x1b[0m', 'Object with data had imported into database.', 'color: #bada55');

      let tree: string[] = []

      function mapDir(dir: string) {
        fs.readdirSync(dir).forEach((file: string) => {
          const abs = path.join(dir, file);
          if (fs.statSync(abs).isDirectory()) return mapDir(abs);
          else return tree.push(abs);
        });
      }

      mapDir(metaNew)

      function sameOldId(a: unknown, b: unknown) {
        const normalize = (value: unknown): string => {
          if (value == null || value === '') return ''
          if (typeof value === 'number' && Number.isFinite(value)) {
            return Number.isInteger(value) ? String(value) : String(value)
          }
          const raw = String(value)
          return /^\d+\.0+$/.test(raw) ? String(Number.parseInt(raw, 10)) : raw
        }
        return normalize(a) === normalize(b)
      }

      function replaceMetaId(name: string) {
        const types = ["_main", "_alt", "_custom1", "_custom2", "_avatar", "_header"]
        for (const type of types) {
          if (!name.includes(type)) continue
          const oldId = name.replace(type, '')
          const found = tagsIds.find((x: OldIdMapping) => sameOldId(x.oldId, oldId))
          if (!found) continue
          name = found.id + type
          break
        }
        return name
      }

      for (const imgPath of tree) { // renaming meta images
        // getting image name with type from path e.g. _main, _alt, _custom1
        const nameOld = path.basename(imgPath, path.extname(imgPath))
        // finding new id of meta
        const nameNew = replaceMetaId(nameOld)
        const newPath = imgPath.replace(nameOld, nameNew)
        if (fs.existsSync(imgPath)) fs.renameSync(imgPath, newPath)
      }

      // составляем массив с путями файлов для будущего переименования
      tree = []
      mapDir(thumbsNew)
      console.log('Renaming media files...');

      function replaceMediaId(name: string) {
        const found = mediaIds.find((x: OldIdMapping) => sameOldId(x.oldId, name))
        if (found) return found.id
        else return name
      }

      for (const imgPath of tree) { // renaming media images
        const nameOld = path.basename(imgPath, path.extname(imgPath))
        const nameNew = String(replaceMediaId(nameOld))
        const newPath = imgPath.replace(nameOld, nameNew)
        if (fs.existsSync(imgPath)) fs.renameSync(imgPath, newPath)
      }
      console.log('\x1b[36m%s\x1b[0m', 'Media files had renamed successfully.', 'color: #bada55');

      await rmrf(tempPath)
      console.log('Removing temp data...');

      // Retain the source indefinitely: it may contain the user's only backups.
      // Importing an archive does not authorize deleting the installed legacy library.

      console.log('\x1b[36m%s\x1b[0m', 'All data has been successfully imported.', 'color: #bada55');

      return "All data has been successfully imported."
    } catch (e: unknown) {
      console.error('migrateFromLowDb import failed:', e)
      throw e instanceof Error ? e : new Error(apiErrorMessage(e) || String(e))
    }
  };

  return {
    checkDataForMigrateFromLowDb,
    cleanDataLowDb,
    createBackupLowDb,
    migrateFromLowDb,
  }
}