import { ref, computed, onMounted, onBeforeUnmount, watch } from 'vue'
import { useAppStore } from '@/stores/app'
import { usePlayerStore } from '@/stores/player'
import { useDialogsStore } from '@/stores/dialogs'
import { useEventBus } from '@/utils/eventBus'
import { checkColorForDarkText } from '@/utils/headerColorUtils'
import { getReadableDuration } from '@/services/formatUtils'
import {
  formatMarkTimeRange,
  getMarkTimelineColor,
  getMarkTimelineIcon,
  getMarkTimelinePositionStyle,
  getMarkTimelineWidthStyle,
} from '@/composable/playerMarkDisplay'
import { getPlayerPreviewAspectRatio } from '@/utils/playerPreviewPosition'
import { loadMarkImageDisplayUrl } from '@/utils/markThumb'
import type { PlayerMark } from '@/types/player'

interface PlayerMarkProps {
  mark: PlayerMark
  controls_width: number
}

export function usePlayerMark(
  props: PlayerMarkProps,
  emit: (event: 'removeMark', mark: PlayerMark) => void,
) {
  const appStore = useAppStore()
  const playerStore = usePlayerStore()
  const dialogsStore = useDialogsStore()
  const eventBus = useEventBus()

  const thumb = ref<string | null>(null)

  const icon = computed(() => getMarkTimelineIcon(props.mark))
  const color = computed(() => getMarkTimelineColor(props.mark))

  const colorMetaIcon = computed(() => {
    const isDark = checkColorForDarkText(color.value)
    return isDark ? 'white' : 'black'
  })

  const previewAspectRatio = computed(() => (
    getPlayerPreviewAspectRatio(playerStore.playlist, playerStore.nowPlaying)
  ))

  // A portrait preview card is too narrow for "start – end" next to the actions.
  const narrowPreview = computed(() => previewAspectRatio.value < 1)

  const time = computed(() => formatMarkTimeRange(
    props.mark,
    (duration) => getReadableDuration(duration),
    { startOnly: narrowPreview.value },
  ))

  const fullTime = computed(() => formatMarkTimeRange(
    props.mark,
    (duration) => getReadableDuration(duration),
  ))

  const position = computed(() => getMarkTimelinePositionStyle(props.mark, playerStore.duration))

  const timeline_width = computed(() => getMarkTimelineWidthStyle(
    props.mark,
    playerStore.duration,
    props.controls_width,
  ))

  const tooltipStyle = computed(() => ({
    aspectRatio: String(previewAspectRatio.value),
  }))

  const getImg = async () => {
    if (!appStore.mediaPath) return

    thumb.value = await loadMarkImageDisplayUrl({
      markId: props.mark.id,
      mediaPath: appStore.mediaPath,
      mediaId: playerStore.media?.id,
    })
  }

  const jumpTo = () => {
    playerStore.playerJumpTo(props.mark.time)
  }

  const edit = () => {
    playerStore.studioMode = true
    if (props.mark.id != null) playerStore.selectedMarkId = props.mark.id
    dialogsStore.openMarkEditing(props.mark)
  }

  const remove = () => {
    emit('removeMark', props.mark)
  }

  const handleUpdateMarkImage = (id: unknown) => {
    if (props.mark.id === Number(id)) {
      void getImg()
    }
  }

  onMounted(() => {
    eventBus.on('updateMarkImage', handleUpdateMarkImage)
    void getImg()
  })

  watch(() => playerStore.media?.id, (mediaId, previousMediaId) => {
    if (!mediaId || mediaId === previousMediaId) return
    void getImg()
  })

  watch(() => appStore.mediaPath, (mediaPath) => {
    if (mediaPath) {
      void getImg()
    }
  })

  onBeforeUnmount(() => {
    eventBus.off('updateMarkImage', handleUpdateMarkImage)
  })

  return {
    playerStore,
    thumb,
    icon,
    color,
    colorMetaIcon,
    time,
    fullTime,
    narrowPreview,
    position,
    timeline_width,
    tooltipStyle,
    jumpTo,
    edit,
    remove,
  }
}
