import {
  galleryFolderChain,
  groupImagesIntoGalleries,
  GALLERY_MIN_IMAGES,
  GALLERY_PERFORMER_MIN_SHARE,
} from '../../shared/galleries'
import {withChangeOperation} from '../db/changeHistory'
import {createGalleriesRepository} from '../db/repositories/galleries'
import {createTagsInMediaRepository} from '../db/repositories/tagsInMedia'
import type {ApiDb} from '../types/db'

/**
 * Gives the gallery's images the gallery's tags (performers), the same way tags are put on any
 * file, so tag filters, the Images tab of a performer and review mode all see them. Already
 * tagged images are left alone, nothing is ever removed, and the change is one undoable step in
 * the change history. `mediaIds` limits it to those images (for newly added ones).
 */
export function applyGalleryTagsToImages(
  db: ApiDb,
  galleryId: number,
  mediaIds?: number[],
): {tagged: number} {
  const repo = createGalleriesRepository(db.drizzle)
  const links = repo.listTagLinks(galleryId)
  if (!links.length) return {tagged: 0}
  const inGallery = new Set(repo.listImageIds(galleryId))
  const targets = (mediaIds ?? [...inGallery]).filter((id) => inGallery.has(id))
  if (!targets.length) return {tagged: 0}

  const items = targets.flatMap((mediaId) => links.map((link) => ({mediaId, tagId: link.tagId, metaId: link.metaId})))
  const inserted = withChangeOperation('gallery-tags', () =>
    db.sqlite.transaction(() => createTagsInMediaRepository(db.drizzle).bulkCreate(items))())
  return {tagged: new Set(inserted.map((row) => row.mediaId)).size}
}

export interface GallerySyncResult {
  created: number
  updated: number
  removed: number
  /** Galleries that received performers from the tags of their images or folder. */
  linked: number
}

export interface GallerySyncOptions {
  minImages?: number
  /**
   * Which galleries get performers detected: only newly found ones (default, so a performer the
   * user removed stays removed), or also existing scanned galleries that have no tags at all.
   */
  detect?: 'new' | 'untagged'
}

/**
 * Performers (tags of person categories) that fit a gallery: those on most of its images and,
 * for folders, those set on the folder itself or any folder above it. Only people count, never
 * generic tags.
 */
export function detectGalleryPerformers(
  db: ApiDb,
  galleries: Array<{id: number; path: string | null; kind: string}>,
): Map<number, number[]> {
  if (!galleries.length) return new Map()
  const found = new Map<number, Set<number>>()
  const add = (galleryId: number, tagId: number) => {
    const set = found.get(galleryId) ?? new Set<number>()
    set.add(tagId)
    found.set(galleryId, set)
  }

  const ids = galleries.map((gallery) => gallery.id)
  const marks = ids.map(() => '?').join(',')
  const sizes = new Map((db.sqlite.prepare(
    `SELECT galleryId AS id, COUNT(*) AS n FROM galleryImages WHERE galleryId IN (${marks}) GROUP BY galleryId`,
  ).all(...ids) as Array<{id: number; n: number}>).map((row) => [row.id, row.n]))

  const onImages = db.sqlite.prepare(`
    SELECT gi.galleryId AS galleryId, tm.tagId AS tagId, COUNT(DISTINCT gi.mediaId) AS n
    FROM galleryImages gi
    JOIN tagsInMedia tm ON tm.mediaId = gi.mediaId
    JOIN tags t ON t.id = tm.tagId AND (t.deletedAt IS NULL OR t.deletedAt = '')
    JOIN meta m ON m.id = t.metaId AND m.categoryKind = 'person'
    WHERE gi.galleryId IN (${marks})
    GROUP BY gi.galleryId, tm.tagId
  `).all(...ids) as Array<{galleryId: number; tagId: number; n: number}>
  for (const row of onImages) {
    const size = sizes.get(row.galleryId) ?? 0
    if (size > 0 && row.n >= Math.ceil(size * GALLERY_PERFORMER_MIN_SHARE)) add(row.galleryId, row.tagId)
  }

  const folderGalleries = galleries.filter((gallery) => gallery.kind === 'folder' && gallery.path)
  if (folderGalleries.length) {
    const tagsByPath = new Map<string, number[]>()
    const onFolders = db.sqlite.prepare(`
      SELECT replace(fp.path, '\\', '/') AS path, tf.tagId AS tagId
      FROM tagsInFolders tf
      JOIN folderPaths fp ON fp.id = tf.folderId
      JOIN tags t ON t.id = tf.tagId AND (t.deletedAt IS NULL OR t.deletedAt = '')
      JOIN meta m ON m.id = t.metaId AND m.categoryKind = 'person'
    `).all() as Array<{path: string; tagId: number}>
    for (const row of onFolders) {
      const list = tagsByPath.get(row.path) ?? []
      list.push(row.tagId)
      tagsByPath.set(row.path, list)
    }
    for (const gallery of folderGalleries) {
      for (const folder of galleryFolderChain(gallery.path as string)) {
        for (const tagId of tagsByPath.get(folder) ?? []) add(gallery.id, tagId)
      }
    }
  }

  return new Map([...found].map(([id, set]) => [id, [...set]]))
}

/**
 * Finds folder and zip galleries among the library's images. Safe to repeat: existing galleries
 * keep their title, details, rating and tags, only their image list is refreshed. A gallery the
 * user hid stays hidden, and one that no longer has enough images is removed.
 */
function sameIds(a: number[] | undefined, b: number[]): boolean {
  if (!a || a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false
  return true
}

export function syncGalleries(db: ApiDb, options: GallerySyncOptions = {}): GallerySyncResult {
  const minImages = options.minImages ?? GALLERY_MIN_IMAGES
  const repo = createGalleriesRepository(db.drizzle)
  const images = db.sqlite.prepare(`
    SELECT m.id AS id, m.path AS path
    FROM media m
    JOIN mediaTypes t ON t.id = m.mediaTypeId
    WHERE lower(t.type) = 'image' AND (m.deletedAt IS NULL OR m.deletedAt = '')
  `).all() as Array<{id: number; path: string}>

  const groups = groupImagesIntoGalleries(images, minImages)
  const existingByPath = new Map(repo.listAutoPaths().map((row) => [row.path, row]))
  const existingImages = repo.listAutoImageIds()
  const result: GallerySyncResult = {created: 0, updated: 0, removed: 0, linked: 0}
  const toDetect: Array<{id: number; path: string | null; kind: string}> = []

  db.drizzle.transaction(() => {
    for (const group of groups) {
      const existing = existingByPath.get(group.path)
      existingByPath.delete(group.path)
      if (existing?.hidden) continue
      if (existing) {
        // Most scans find nothing new: rewriting every gallery's image order each time was the slow part.
        if (!sameIds(existingImages.get(existing.id), group.mediaIds)) {
          repo.replaceImages(existing.id, group.mediaIds)
          result.updated += 1
        }
        if (existing.coverMediaId == null || !group.mediaIds.includes(existing.coverMediaId)) {
          repo.update(existing.id, {coverMediaId: group.mediaIds[0]})
        }
        if (options.detect === 'untagged' && !repo.listTagIds(existing.id).length) {
          toDetect.push({id: existing.id, path: group.path, kind: group.kind})
        }
        continue
      }
      const created = repo.create({
        title: group.title,
        kind: group.kind,
        path: group.path,
        coverMediaId: group.mediaIds[0],
      })
      repo.replaceImages(created.id, group.mediaIds)
      result.created += 1
      toDetect.push({id: created.id, path: group.path, kind: group.kind})
    }

    // Whatever is left no longer has a folder/zip with enough images. Hidden rows stay as a memory.
    for (const gone of existingByPath.values()) {
      if (gone.hidden) continue
      repo.delete(gone.id)
      result.removed += 1
    }
  })

  // Detection runs on the finished image lists; the performers are the only thing it ever sets.
  for (const [galleryId, tagIds] of detectGalleryPerformers(db, toDetect)) {
    if (!tagIds.length) continue
    repo.setTags(galleryId, tagIds)
    result.linked += 1
  }

  return result
}
