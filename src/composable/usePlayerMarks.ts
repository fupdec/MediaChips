import { ref, computed, onMounted, onBeforeUnmount, watch } from 'vue'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import { useItemsStore } from '@/stores/items'
import { useEventBus } from '@/utils/eventBus'
import { getReadableDuration } from '@/services/formatUtils'
import {
  filterMarksByTypes,
  getMarkListColor,
  getMarkListIcon,
  getMarkTypeFilterValue,
} from '@/composable/playerMarkDisplay'
import {
  ensureMarkThumb,
  getMarkImagePath,
  loadMarkImageDisplayUrl,
} from '@/utils/markThumb'
import { checkFileExists } from '@/services/fileService'
import {isRemoteMediaPath} from '@shared/remoteMedia'
import type { PlayerMark } from '@/types/player'
import { MARK_FILTER_CHAPTER, getAssignedArrayMetas } from '@/utils/markAdding'

interface UsePlayerMarksOptions {
  emit: {
    (event: 'removeMark', mark: PlayerMark): void
    (event: 'editMark', mark: PlayerMark): void
  }
}

export function usePlayerMarks({ emit }: UsePlayerMarksOptions) {
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const itemsStore = useItemsStore()
  const eventBus = useEventBus()

  const marksType = ref<Array<string | number>>(['favorite', 'bookmark', MARK_FILTER_CHAPTER])
  const is_thumbs_loaded = ref(false)

  const player = computed(() => playerStore)

  /** Filter values (favorite/bookmark/chapter/metaId) actually present among this video's marks. */
  const presentFilterValues = computed(() => {
    const values = new Set<string | number>()
    for (const mark of playerStore.marks) {
      const value = getMarkTypeFilterValue(mark)
      if (value != null) values.add(value)
    }
    return values
  })

  const hasFavoriteMarks = computed(() => presentFilterValues.value.has('favorite'))
  const hasBookmarkMarks = computed(() => presentFilterValues.value.has('bookmark'))
  const hasChapterMarks = computed(() => presentFilterValues.value.has(MARK_FILTER_CHAPTER))

  /** Only categories that actually have a mark on this video — not every category in the app. */
  const assigned = computed(() =>
    getAssignedArrayMetas(itemsStore.assigned).filter((item) =>
      item.meta?.id != null && presentFilterValues.value.has(Number(item.meta.id)),
    ),
  )

  const marks = computed(() => filterMarksByTypes(playerStore.marks, marksType.value))

  const loadMarkThumb = async (mark: PlayerMark & { thumb?: string }) => {
    if (!appStore.mediaPath || mark.id == null) return

    mark.thumb = await loadMarkImageDisplayUrl({
      markId: mark.id,
      mediaPath: appStore.mediaPath,
      mediaId: playerStore.media?.id,
    })
  }

  let thumbsRun = 0

  const getThumbs = async () => {
    // The thumbs are only shown in the sidebar; opening it loads them.
    if (!appStore.mediaPath || !playerStore.marksVisible) return

    const run = ++thumbsRun
    is_thumbs_loaded.value = false
    const mediaId = playerStore.media?.id
    const videoPath = playerStore.media?.path

    for (const mark of playerStore.marks) {
      // A newer call (another video, refreshed marks) loads the list again from the start.
      if (run !== thumbsRun) return
      if (mark.id != null && mediaId != null && !isRemoteMediaPath(videoPath)) {
        const imgPath = getMarkImagePath(appStore.mediaPath, mark.id)
        try {
          if (!(await checkFileExists(imgPath))) {
            await ensureMarkThumb({
              mark,
              mediaId,
              mediaPath: appStore.mediaPath,
              videoPath,
            })
          }
        } catch {
          // Keep video-thumb / unavailable fallback from loadMarkImageDisplayUrl.
        }
      }
      await loadMarkThumb(mark)
    }
    if (run !== thumbsRun) return

    is_thumbs_loaded.value = true
  }

  const getDuration = (duration: number) => getReadableDuration(duration)

  const jumpTo = (time: number) => {
    playerStore.playerJumpTo(time)
  }

  const edit = (mark: PlayerMark) => {
    emit('editMark', mark)
  }

  const remove = (mark: PlayerMark) => {
    emit('removeMark', mark)
  }

  const handleUpdateMarkImage = (id: unknown) => {
    if (!playerStore.marksVisible) return
    const mark = playerStore.marks.find((item) => Number(item.id) === Number(id))
    if (mark) void loadMarkThumb(mark)
  }

  const ensureMetaTypeSelected = (metaId: string | number | null | undefined) => {
    if (metaId != null && !marksType.value.some((type) => type == metaId)) {
      marksType.value.push(metaId)
    }
  }

  watch(() => playerStore.marks, (storeMarks) => {
    getThumbs()

    storeMarks.forEach((mark) => {
      if (mark.type !== 'meta') return
      ensureMetaTypeSelected(mark.meta?.id ?? mark.metaId)
    })
  })

  watch(() => playerStore.marksVisible, (visible) => {
    if (visible) void getThumbs()
  })

  watch(() => appStore.mediaPath, (mediaPath) => {
    if (mediaPath) {
      getThumbs()
    }
  })

  watch(assigned, (arr) => {
    arr.forEach((i) => ensureMetaTypeSelected(i.meta?.id))
  }, { immediate: true })

  const handleRefreshMarkThumbs = () => {
    getThumbs()
  }

  onMounted(() => {
    eventBus.on('updateMarkImage', handleUpdateMarkImage)
    eventBus.on('refreshMarkThumbs', handleRefreshMarkThumbs)
    getThumbs()
  })

  onBeforeUnmount(() => {
    eventBus.off('updateMarkImage', handleUpdateMarkImage)
    eventBus.off('refreshMarkThumbs', handleRefreshMarkThumbs)
  })

  return {
    player,
    marksType,
    is_thumbs_loaded,
    assigned,
    hasFavoriteMarks,
    hasBookmarkMarks,
    hasChapterMarks,
    marks,
    getThumbs,
    getIcon: getMarkListIcon,
    getColor: getMarkListColor,
    getDuration,
    jumpTo,
    edit,
    remove,
  }
}
