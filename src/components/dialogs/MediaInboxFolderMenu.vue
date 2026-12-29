<template>
  <v-menu location="bottom end" :close-on-content-click="false">
    <template #activator="{ props: menuProps }">
      <v-btn
        v-bind="menuProps"
        variant="tonal"
        rounded="xl"
        size="small"
        prepend-icon="mdi-folder-eye-outline"
        append-icon="mdi-menu-down"
      >
        {{ t('media_inbox.folder_menu') }}
      </v-btn>
    </template>
    <div class="folder-menu">
      <button
        type="button"
        role="switch"
        class="folder-menu__row"
        :aria-checked="watching"
        :disabled="busy"
        @click="setFolderWatch(folderId, !watching)"
      >
        <v-icon size="16" :color="watching ? 'success' : 'warning'">
          {{ watching ? 'mdi-eye-outline' : 'mdi-pause-circle-outline' }}
        </v-icon>
        <span class="folder-menu__label">
          {{ watching ? t('settings_labels.tools.watching') : t('settings_labels.tools.paused') }}
        </span>
        <v-icon size="20" :color="watching ? 'primary' : undefined">
          {{ watching ? 'mdi-toggle-switch' : 'mdi-toggle-switch-off-outline' }}
        </v-icon>
      </button>
      <v-divider class="my-1" />
      <button
        v-for="type in mediaTypes"
        :key="type.id"
        type="button"
        role="checkbox"
        class="folder-menu__row"
        :aria-checked="hasType(type.id)"
        :disabled="busy || !watching"
        @click="setFolderType(folderId, Number(type.id), !hasType(type.id))"
      >
        <v-icon size="16">mdi-{{ type.icon || 'file' }}</v-icon>
        <span class="folder-menu__label">{{ getMediaTypeName(type, t) }}</span>
        <v-icon size="16" :color="hasType(type.id) ? 'primary' : undefined">
          {{ hasType(type.id) ? 'mdi-checkbox-marked' : 'mdi-checkbox-blank-outline' }}
        </v-icon>
      </button>
      <v-divider class="my-1" />
      <button
        type="button"
        class="folder-menu__row text-error"
        :disabled="busy"
        @click="removeFolder(folderId, folderName)"
      >
        <v-icon size="16">mdi-folder-remove-outline</v-icon>
        <span class="folder-menu__label">{{ t('media_inbox.remove_folder') }}</span>
      </button>
    </div>
  </v-menu>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useWatchedFolderActions} from '@/composable/useWatchedFolderActions'
import {isFolderWatchEnabled} from '@/services/watcherUtils'
import {useAppStore} from '@/stores/app'
import {useWatcherStore} from '@/stores/watcher'
import {getManagedMediaTypesIncludingHidden} from '@/utils/mediaType'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'

const props = defineProps<{folderId: number; folderName: string}>()
const {t} = useI18n()
const appStore = useAppStore()
const watcherStore = useWatcherStore()
const {busy, setFolderWatch, setFolderType, removeFolder} = useWatchedFolderActions()

const mediaTypes = computed(() => getManagedMediaTypesIncludingHidden(appStore.mediaTypes))
const folder = computed(() => watcherStore.folders.find((entry) => Number(entry.id) === props.folderId))
const watching = computed(() => Boolean(folder.value && isFolderWatchEnabled(folder.value)))

function hasType(id: number) {
  return Boolean(folder.value?.types.some((type) => Number(type.id) === Number(id)))
}
</script>

<style scoped>
.folder-menu {
  min-width: 200px;
  max-width: 280px;
  padding: 4px;
  border-radius: 10px;
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.25);
}

.folder-menu__row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-height: 32px;
  padding: 4px 8px;
  border-radius: 6px;
  font-size: 0.8125rem;
  text-align: start;
}

.folder-menu__row:hover:not(:disabled),
.folder-menu__row:focus-visible {
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.folder-menu__row:disabled {
  opacity: 0.5;
}

.folder-menu__label {
  flex: 1;
}
</style>
