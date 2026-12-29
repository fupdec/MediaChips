<template>
  <div>
    <SettingsSwitch
      option="watchFolders"
      icon-text="eye-outline"
      icon-color="primary"
      :title="t('settings_labels.tools.watch_folders')"
      :disabled="watcherStore.busy"
    />

    <div v-if="!watcherStore.folders.length" class="text-center pa-4">
      <v-icon size="36" color="primary">mdi-folder-eye-outline</v-icon>
      <div class="text-subtitle-2 mt-1">{{ t('settings_labels.tools.folders_empty') }}</div>
    </div>
    <div v-else class="text-caption text-medium-emphasis my-4">{{ t('media_inbox.folders_hint') }}</div>

    <div
      v-for="folder in watcherStore.folders"
      :key="folder.id ?? folder.path"
      class="media-inbox-folder"
    >
      <div class="d-flex align-center ga-2">
        <div class="media-inbox-folder__meta">
          <div class="media-inbox-folder__name">{{ folderName(folder) }}</div>
          <div class="media-inbox-folder__path text-caption text-medium-emphasis" :title="formatDisplayPath(folder.path)">
            {{ formatDisplayPath(folder.path) }}
          </div>
        </div>
        <v-switch
          :model-value="isFolderWatchEnabled(folder)"
          :label="isFolderWatchEnabled(folder) ? t('settings_labels.tools.watching') : t('settings_labels.tools.paused')"
          :disabled="busy"
          color="primary"
          density="compact"
          hide-details
          inset
          class="flex-grow-0"
          @update:model-value="setFolderWatch(Number(folder.id), Boolean($event))"
        />
        <v-btn
          icon="mdi-delete-outline"
          variant="text"
          size="small"
          color="error"
          :disabled="busy"
          :title="t('media_inbox.remove_folder')"
          :aria-label="t('media_inbox.remove_folder')"
          @click="removeFolder(Number(folder.id), folderName(folder))"
        />
      </div>
      <div class="d-flex flex-wrap ga-2 mt-3">
        <v-chip
          v-for="type in mediaTypes"
          :key="type.id"
          size="small"
          :color="hasType(folder, type.id) ? 'primary' : undefined"
          :variant="hasType(folder, type.id) ? 'flat' : 'outlined'"
          :prepend-icon="`mdi-${type.icon || 'file'}`"
          :aria-pressed="hasType(folder, type.id)"
          :disabled="busy || !isFolderWatchEnabled(folder)"
          @click="setFolderType(Number(folder.id), Number(type.id), !hasType(folder, type.id))"
        >
          {{ getMediaTypeName(type, t) }}
        </v-chip>
      </div>
    </div>

    <v-btn
      class="mt-3"
      variant="tonal"
      rounded="xl"
      size="small"
      prepend-icon="mdi-cog-outline"
      @click="emit('settings')"
    >
      {{ t('media_inbox.folder_settings') }}
    </v-btn>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import SettingsSwitch from '@/components/ui/SettingsSwitch.vue'
import {useWatchedFolderActions} from '@/composable/useWatchedFolderActions'
import {isFolderWatchEnabled, type WatchedFolderEntry} from '@/services/watcherUtils'
import {useAppStore} from '@/stores/app'
import {useWatcherStore} from '@/stores/watcher'
import {formatDisplayPath} from '@/utils/displayPath'
import {getManagedMediaTypesIncludingHidden} from '@/utils/mediaType'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'

const emit = defineEmits<{settings: []}>()
const {t} = useI18n()
const appStore = useAppStore()
const watcherStore = useWatcherStore()
const {busy, setFolderWatch, setFolderType, removeFolder} = useWatchedFolderActions()

const mediaTypes = computed(() => getManagedMediaTypesIncludingHidden(appStore.mediaTypes))

function folderName(folder: WatchedFolderEntry) {
  return folder.name || formatDisplayPath(folder.path)
}

function hasType(folder: WatchedFolderEntry, id: number) {
  return folder.types.some((type) => Number(type.id) === Number(id))
}
</script>

<style scoped>
.media-inbox-folder {
  padding: 12px;
  margin-bottom: 12px;
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), 0.04);
}

.media-inbox-folder__meta {
  flex: 1;
  min-width: 0;
}

.media-inbox-folder__name {
  font-weight: 600;
  font-size: 0.875rem;
}

.media-inbox-folder__name,
.media-inbox-folder__path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
