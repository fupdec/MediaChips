import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {invalidateHomeMediaCache} from '@/composable/useHomeMedia'
import {mediaComicsApi} from '@/services/typedApi/mediaComics'
import {notifyRequestError} from '@/services/requestErrorNotice'
import type {MediaItem} from '@/types/stores'
import type {ComicProgress} from '@shared/comics'

export function openComic(media: MediaItem | null | undefined): void {
  if (!media?.id) return
  useDialogsStore().openComicReader(media)
}

/** Show new progress on the open cards; the home page asks the server again next time. */
export function applyComicProgress(progress: ComicProgress, pageCount: number): void {
  useItemsStore().updateItem({
    id: progress.mediaId,
    item: {currentPage: progress.currentPage, comicFinished: progress.finished, pageCount},
  })
  invalidateHomeMediaCache()
}

export async function setComicFinished(media: Pick<MediaItem, 'id'>, finished: boolean): Promise<void> {
  try {
    // Reading the details first also covers a comic added by the fast import, which has no record yet.
    const {data: comic} = await mediaComicsApi.details(media.id)
    const {data} = await mediaComicsApi.saveProgress(media.id, finished ? {finished} : {finished, page: 0})
    applyComicProgress(data, comic.pageCount)
  } catch (error) {
    void notifyRequestError(error)
  }
}
