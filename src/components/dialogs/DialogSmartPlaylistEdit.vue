<template>
  <div>
    <AppDialog
      v-if="dialog"
      :model-value="dialog"
      :title="t('playlists.editing_smart_playlist')"
      icon="playlist-star"
      size="lg"
      :buttons="buttons"
      :guard="guard"
    >
      <v-form
        v-model="valid"
        ref="formRef"
        class="mb-4"
        @submit.prevent="applyName"
      >
        <v-text-field
          v-model="name"
          :rules="[nameRules]"
          :label="t('playlists.playlist_name')"
          autofocus
          variant="outlined"
          density="comfortable"
          rounded="lg"
        />
      </v-form>

      <div class="text-subtitle-1 font-weight-medium mb-2">
        {{ t('playlists.smart_playlist_filters') }}
      </div>
      <div class="text-body-2 text-medium-emphasis mb-4">
        {{ t('playlists.smart_playlist_filters_hint') }}
      </div>

      <v-progress-linear
        v-if="loading"
        indeterminate
        color="primary"
        class="mb-4"
      />

      <FiltersChips
        v-else-if="filterRows.length"
        :filters="filterRows"
        readonly
        is-tooltip
      />

      <div
        v-else
        class="text-body-2 text-medium-emphasis"
      >
        {{ t('filters.no_saved_filters') }}
      </div>
    </AppDialog>

    <DialogConfirm
      v-if="dialogDelete"
      variant="delete"
      :dialog="dialogDelete"
      @close="dialogDelete = false"
      @delete="deletePlaylist"
      :text="t('playlists.delete_smart_playlist_confirm')"
    />
  </div>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted} from 'vue'
import type {PropType} from 'vue'
import type {VFormInstance} from '@/types/vue'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {loadSmartPlaylistFilter} from '@/services/playlistItems'
import {validateName} from '@/services/formatUtils'
import {setNotification} from '@/services/notificationService'
import AppDialog from '@/components/elements/AppDialog.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'
import FiltersChips from '@/components/elements/FiltersChips.vue'
import {buildM3uPlaylist, downloadTextFile, playlistExportFilename} from '@/utils/playlistExport'
import type {FilterObject} from '@/types/common'
import type {SavedFilter} from '@/types/stores'
import type {MediaItem} from '@/types/stores'

interface SaveFileResult {
  canceled?: boolean
  filePath?: string
}

const props = defineProps({
  dialog: Boolean,
  playlist: {
    type: Object as PropType<SavedFilter>,
    default: undefined,
  },
})

const emit = defineEmits(['close', 'updatePlaylist', 'delete'])

const {t} = useI18n()

const dialogDelete = ref(false)
const valid = ref(false)
const name = ref('')
const filterRows = ref<FilterObject[]>([])
const loading = ref(false)
const exporting = ref(false)
const saving = ref(false)
const formRef = ref<VFormInstance>(null)

const buttons = computed(() => [
  {
    icon: 'file-export',
    text: t('playlists.export'),
    action: exportPlaylist,
    disabled: exporting.value,
  },
  {
    icon: 'delete',
    text: t('common.delete'),
    color: 'error',
    action: () => {
      dialogDelete.value = true
    },
  },
  {
    icon: 'content-save',
    text: t('common.save'),
    color: 'success',
    shortcut: 'mod+s',
    loading: saving.value,
    action: applyName,
  },
])

const guard = useUnsavedGuard({
  snapshot: () => name.value || '',
  close: () => emit('close'),
  busy: () => saving.value,
})

watch(() => props.dialog, (newVal) => {
  if (newVal && props.playlist) {
    name.value = props.playlist.name || ''
    guard.markClean()
    loadFilterRows()
  }
})

const nameRules = (value: string) => {
  const result = validateName(value)
  return result === true ? true : t(result)
}

const loadFilterRows = async () => {
  if (!props.playlist?.id) return

  loading.value = true
  filterRows.value = []

  try {
    filterRows.value = (await loadSmartPlaylistFilter(props.playlist.id))?.filters || []
  } catch (error) {
    console.error(error)
  } finally {
    loading.value = false
  }
}

const applyName = async () => {
  if (saving.value) return
  await formRef.value?.validate()
  if (!valid.value || saving.value || !props.playlist?.id) return

  saving.value = true
  try {
    await typedApi.updateSavedFilter(props.playlist.id, {
      name: name.value,
    })
    emit('updatePlaylist')
    emit('close')
  } catch (error) {
    console.error(error)
    void notifyRequestError(error)
  } finally {
    saving.value = false
  }
}

const deletePlaylist = () => {
  emit('delete')
  dialogDelete.value = false
}

const exportPlaylist = async () => {
  if (!props.playlist?.id) return

  exporting.value = true

  try {
    const response = await typedApi.getSavedFilterMedia(props.playlist.id, {mode: 'play'})
    const videos = (response.data?.items || []).map((item: MediaItem) => ({
      media: item,
      ...item,
    }))

    if (!videos.length) {
      setNotification({
        type: 'warning',
        title: t('playlists.export'),
        text: t('playlists.export_empty'),
      })
      return
    }

    const content = buildM3uPlaylist(videos, name.value || props.playlist?.name)
    const defaultPath = playlistExportFilename(name.value || props.playlist?.name)
    const filters = [{name: 'M3U Playlist', extensions: ['m3u8', 'm3u']}]

    if (window.electronAPI?.invoke) {
      const result = await window.electronAPI.invoke('dialog:saveFile', {
        defaultPath,
        content,
        filters,
      }) as SaveFileResult

      if (result?.canceled) return

      setNotification({
        type: 'success',
        title: t('playlists.export'),
        text: t('playlists.export_success', {path: result.filePath}),
      })
      return
    }

    downloadTextFile(content, defaultPath)
    setNotification({
      type: 'success',
      title: t('playlists.export'),
      text: t('playlists.export_success', {path: defaultPath}),
    })
  } catch (error: unknown) {
    console.error(error)
    const message = error instanceof Error ? error.message : String(error)
    setNotification({
      type: 'error',
      title: t('playlists.export'),
      text: message,
    })
  } finally {
    exporting.value = false
  }
}

onMounted(() => {
  if (props.dialog && props.playlist) {
    name.value = props.playlist.name || ''
    guard.markClean()
    loadFilterRows()
  }
})
</script>
