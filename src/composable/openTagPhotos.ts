import path from 'path-browserify'
import {loadTagPhotos} from '@/composable/tagPhotoSlideshow'
import {checkFileExists} from '@/services/fileService'
import {useEventBus} from '@/utils/eventBus'
import {resolveTagPhotoUrl, resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {tagPhotoLabel} from '@shared/tagPhotos'

/**
 * Opens a tag's photos (with their year and caption) in the built-in viewer. A tag that has a
 * main image but no photos shows just that image. Returns false when the tag has nothing to show.
 */
export async function openTagPhotosViewer(input: {
  dbPath: string
  metaId: number | string
  tagId: number | string
  t: (key: string) => string
}): Promise<boolean> {
  const {dbPath, metaId, tagId, t} = input
  const sources: Array<{src: string; name?: string}> = []
  for (const photo of await loadTagPhotos(Number(tagId))) {
    sources.push({
      src: resolveTagPhotoUrl(dbPath, photo.id),
      name: tagPhotoLabel(photo) || t('tags.photos_tab'),
    })
  }
  if (!sources.length) {
    const file = path.join(dbPath, 'meta', String(metaId), `${tagId}_main.jpg`)
    if (await checkFileExists(file)) {
      sources.push({src: resolveTagThumbDisplayUrl({dbPath, metaId, tagId, type: 'main'}), name: t('tags.photos_slot_main')})
    }
  }
  if (!sources.length) return false
  useEventBus().emit('viewImage', {sources, index: 0})
  return true
}
