import path from 'path-browserify'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {buildLocalFileUrl} from '@/services/fileService'
import {
  isThumbUnavailable,
  resolveMediaThumbDisplayUrl,
  resolveTagThumbDisplayUrl,
} from '@/utils/thumbSource'
import {findMediaTypeById, getMediaDeleteAssetFolder, isFileMediaType} from '@/utils/mediaType'
import type {MediaItem, Tag} from '@/types/stores'

const STACK_THUMB_MAX_EDGE = 360

export function selectionThumbSrc(id: number): string | null {
  const appStore = useAppStore()
  const itemsStore = useItemsStore()
  const bust = itemsStore.thumbRefreshKeys[id] ?? 0

  if (itemsStore.type === 'tag') {
    const tag = itemsStore.getItemById(id) as Tag | undefined
    const metaId = tag?.metaId ?? itemsStore.meta?.id
    if (!appStore.dbPath || metaId == null) return null
    const src = resolveTagThumbDisplayUrl({
      dbPath: appStore.dbPath,
      metaId,
      tagId: id,
      type: 'main',
      cacheBust: bust || false,
    })
    return isThumbUnavailable(src) ? null : src
  }

  if (!appStore.mediaPath) return null
  const item = itemsStore.getItemById(id) as MediaItem | undefined
  const mediaType = findMediaTypeById(appStore.mediaTypes, item?.mediaTypeId)
  // Files never get a generated picture.
  if (isFileMediaType(mediaType)) return null
  const folder = getMediaDeleteAssetFolder(mediaType) || 'videos'

  if (bust) {
    return buildLocalFileUrl(
      path.join(appStore.mediaPath, folder, 'thumbs', `${id}.jpg`),
      false,
      bust,
      {maxEdge: STACK_THUMB_MAX_EDGE},
    )
  }

  const url = resolveMediaThumbDisplayUrl(
    appStore.mediaPath,
    folder,
    id,
    'thumbs',
    {maxEdge: STACK_THUMB_MAX_EDGE},
  )
  return url && !isThumbUnavailable(url) ? url : null
}
