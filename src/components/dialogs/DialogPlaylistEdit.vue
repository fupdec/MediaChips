<template>
  <div>
    <v-dialog
      v-if="dialog"
      :model-value="dialogLocal"
      @update:model-value="onToggle"
      :fullscreen="smAndDown"
      scrollable
      width="1600"
    >
      <v-card rounded="xl">
        <DialogHeader
          icon="playlist-edit"
          @close="requestClose"
          :dirty="dirty"
          :save-action="apply"
          :header="t('playlists.editing_playlist')"
          :buttons="buttons"
          closable
        />

        <div class="playlist-edit-toolbar">
          <v-form
            v-model="valid"
            ref="form"
            class="playlist-name-form"
            @submit.prevent="apply"
          >
            <label class="playlist-name-label" for="playlist-edit-name">
              {{ t('playlists.playlist_name') }}
            </label>
            <v-text-field
              id="playlist-edit-name"
              class="playlist-name-input"
              v-model="name"
              :rules="[nameRules]"
              :placeholder="t('playlists.playlist_name')"
              hide-details="auto"
              autofocus
              variant="solo"
              flat
              density="compact"
              rounded="lg"
            >
              <template #prepend-inner>
                <v-icon class="playlist-name-icon" size="20">mdi-playlist-music-outline</v-icon>
              </template>
              <template #append-inner>
                <v-btn
                  @click="apply"
                  :disabled="!valid"
                  class="playlist-name-save"
                  prepend-icon="mdi-check"
                  size="small"
                  rounded="lg"
                  color="primary"
                  variant="tonal"
                  :title="t('playlists.update_name')"
                >{{ t('common.save') }}</v-btn>
              </template>
            </v-text-field>
          </v-form>

          <v-switch
            v-model="listView"
            :label="t('playlists.list_view')"
            inset
            color="primary"
            hide-details
            density="compact"
          ></v-switch>
        </div>
        <v-card-text class="playlist-edit-content">
          <v-alert v-if="videos.length == 0"
            type="info"
            variant="text"> {{ t('playlists.no_videos_added') }}
          </v-alert>

          <draggable
            v-model="videos"
            v-bind="dragOptions"
            :disabled="reordering"
            @start="drag=true"
            @end="reorderVideos"
            item-key="mediaId"
            :class="{'videos-grid': !listView, 'videos-list': listView}"
          >
            <template #item="{element, index}">
              <v-card rounded="lg"
                elevation="0"
                class="playlist-edit-item">
                <span class="position">{{ index + 1 }}</span>

                <v-img
                  v-if="is_thumbs_loaded"
                  :src="element.thumb"
                  :aspect-ratio="16/9"
                  class="playlist-item-thumb"
                  draggable="false"
                  @dragstart.prevent
                  cover
                ></v-img>

                <div class="playlist-item-name" :title="playlistMediaName(element)">
                  {{ playlistMediaName(element) }}
                </div>

                <v-card-actions>
                  <v-btn @click="removeVideo(element)"
                    :disabled="reordering"
                    class="playlist-remove"
                    variant="text"
                    color="error"
                    size="x-small"
                    icon="mdi-close"
                    :title="t('common.remove')"
                    :aria-label="t('common.remove')"
                  />

                  <v-spacer></v-spacer>

                  <v-btn
                    @click="moveVideo(index, 'first')"
                    :disabled="reordering || index === 0"
                    icon="mdi-arrow-collapse-up"
                    size="x-small"
                    variant="text"
                    :title="t('playlists.move_first')"
                    :aria-label="t('playlists.move_first')"
                  />
                  <v-btn
                    @click="moveVideo(index, 'last')"
                    :disabled="reordering || index === videos.length - 1"
                    icon="mdi-arrow-collapse-down"
                    size="x-small"
                    variant="text"
                    :title="t('playlists.move_last')"
                    :aria-label="t('playlists.move_last')"
                  />

                  <v-btn class="btn-draggable"
                    size="x-small"
                    :aria-label="t('navigation.reorder_library_item')"
                    :title="t('navigation.reorder_library_item')"
                    icon>
                    <v-icon>mdi-drag</v-icon>
                  </v-btn>
                </v-card-actions>
              </v-card>
            </template>
          </draggable>
        </v-card-text>
      </v-card>
    </v-dialog>

    <DialogUnsaved v-model="unsavedConfirm" @discard="discard" />

    <DialogConfirm
      v-if="dialogDeletePlaylist"
      variant="delete"
      :dialog="dialogDeletePlaylist"
      @close="dialogDeletePlaylist = false"
      @delete="deletePlaylist"
      :text="t('playlists.delete_confirm')"
    />
  </div>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted} from 'vue';
import type {PropType} from 'vue'
import type {VFormInstance} from '@/types/vue'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify';
import {storeToRefs} from 'pinia';
import draggable from 'vuedraggable';
import {typedApi} from '@/services/typedApi';
import {movePlaylistItem} from '@/utils/playlistOrder'
import {playlistMediaName} from '@/utils/playlistMediaName'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {validateName} from '@/services/formatUtils';
import {setNotification} from '@/services/notificationService';
import {useAppStore} from '@/stores/app';
import DialogHeader from '@/components/elements/DialogHeader.vue';
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue';
import DialogUnsaved from '@/components/dialogs/DialogUnsaved.vue';
import {useUnsavedGuard} from '@/composable/useUnsavedGuard';
import sortBy from 'lodash/sortBy';
import {buildM3uPlaylist, downloadTextFile, playlistExportFilename} from '@/utils/playlistExport';
import type {Playlist} from '@/types/stores'
import type {PlaylistMediaLink} from '@shared/entities/playlist'

interface DialogHeaderButton {
  icon?: string
  text?: string
  color?: string
  variant?: string
  disabled?: boolean
  action?: () => void | Promise<void>
}

interface SaveFileResult {
  canceled?: boolean
  filePath?: string
}

const props = defineProps({
  dialog: Boolean,
  playlist: {
    type: Object as PropType<Playlist>,
    default: undefined,
  },
});

const emit = defineEmits(['close', 'updatePlaylist', 'delete']);

const {smAndDown} = useDisplay();
const appStore = useAppStore();
const {mediaPath} = storeToRefs(appStore);
const {t} = useI18n()

const listView = ref(false);
const dialogLocal = ref(props.dialog);
const dialogDeletePlaylist = ref(false);
const valid = ref(false);
const name = ref('');
const videos = ref<PlaylistMediaLink[]>([]);
const is_thumbs_loaded = ref(false);
const drag = ref(false);
const reordering = ref(false)
const form = ref<VFormInstance>(null);

// Only the name waits for saving: order and removals are stored right away.
const {dirty, confirmOpen: unsavedConfirm, markClean, requestClose, discard, onToggle} = useUnsavedGuard({
  snapshot: () => name.value || '',
  close: () => emit('close'),
})

const buttons = computed((): DialogHeaderButton[] => [
  {
    icon: "file-export",
    text: t('playlists.export'),
    action: exportPlaylist,
    disabled: videos.value.length === 0,
  },
  {
    icon: "delete",
    text: t('common.delete'),
    color: "error",
    variant: "flat",
    action: () => {
      dialogDeletePlaylist.value = true;
    },
  },
]);

const dragOptions = {
  handle: '.btn-draggable',
  animation: 300,
  group: "description",
  disabled: false,
  ghostClass: "ghost"
};

// Следим за изменением props.dialog
watch(() => props.dialog, (newVal) => {
  dialogLocal.value = newVal;
  if (newVal && props.playlist) {
    initButtons();
    getVideos();
  }
});

// Следим за изменением dialogLocal и эмитим событие при закрытии
watch(dialogLocal, (newVal) => {
  if (!newVal) {
    close();
  }
});

const initButtons = () => {
  name.value = String(props.playlist?.name ?? '');
  markClean();
};

const nameRules = (value: string) => {
  const result = validateName(value)
  return result === true ? true : t(result)
};

const apply = async () => {
  if (!form.value || !props.playlist) return
  await form.value.validate();
  if (!valid.value) return;

  try {
    await typedApi.updatePlaylist(props.playlist.id, {
      name: name.value,
    });
    markClean();
    emit("updatePlaylist");
  } catch (e) {
    console.error(e);
    void notifyRequestError(e)
  }
};

const close = () => {
  emit("close");
};

const deletePlaylist = () => {
  emit("delete");
  dialogDeletePlaylist.value = false;
};

const exportPlaylist = async () => {
  if (videos.value.length === 0) {
    setNotification({
      type: 'warning',
      title: t('playlists.export'),
      text: t('playlists.export_empty'),
    })
    return
  }

  const content = buildM3uPlaylist(
    videos.value as Parameters<typeof buildM3uPlaylist>[0],
    name.value || String(props.playlist?.name ?? ''),
  )
  const defaultPath = playlistExportFilename(name.value || props.playlist?.name)
  const filters = [{name: 'M3U Playlist', extensions: ['m3u8', 'm3u']}]

  try {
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
        text: t('playlists.export_success', {path: result.filePath ?? ''}),
      })
      return
    }

    downloadTextFile(content, defaultPath)
    setNotification({
      type: 'success',
      title: t('playlists.export'),
      text: t('playlists.export_success', {path: defaultPath}),
    })
  } catch (error) {
    console.error(error)
    setNotification({
      type: 'error',
      title: t('playlists.export'),
      text: error instanceof Error ? error.message : String(error),
    })
  }
};

const getVideos = async () => {
  if (!props.playlist) return
  is_thumbs_loaded.value = false;
  try {
    const res = await typedApi.getMediaInPlaylist(props.playlist.id);

    videos.value = sortBy(res.data || [], "order");

    for (const video of videos.value) {
      video.thumb = resolveMediaThumbDisplayUrl(
        mediaPath.value,
        'videos',
        video.mediaId,
      ) ?? undefined
    }

    is_thumbs_loaded.value = true;
  } catch (error) {
    console.error(error);
  }
};

const removeVideo = async (video: PlaylistMediaLink) => {
  if (!props.playlist) return
  try {
    await typedApi.deleteMediaInPlaylists({
      mediaId: video.mediaId,
      playlistId: props.playlist.id,
    });
    await getVideos();
  } catch (error) {
    console.error(error);
    void notifyRequestError(error)
  }
};

const moveVideo = async (index: number, destination: 'first' | 'last') => {
  if (reordering.value) return
  videos.value = movePlaylistItem(videos.value, index, destination)
  await reorderVideos()
}

const reorderVideos = async () => {
  drag.value = false;
  reordering.value = true

  const reorderedVideos = videos.value.map((video, index) => ({
    mediaId: video.mediaId,
    playlistId: video.playlistId,
    order: index,
  }));

  try {
    await typedApi.updateMediaInPlaylistsOrder(reorderedVideos);
    emit("updatePlaylist");
  } catch (error) {
    console.error(error);
    void notifyRequestError(error)
    // Show the saved order again instead of the one that was not stored.
    await getVideos()
  } finally {
    reordering.value = false
  }
};

onMounted(() => {
  if (props.dialog && props.playlist) {
    initButtons();
    getVideos();
  }
});
</script>

<style scoped lang="scss">
.playlist-edit-toolbar {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  gap: 20px;
  padding: 16px 20px;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.08);
}

.playlist-name-form {
  flex: 1;
  max-width: 480px;
  min-width: 0;
}

.playlist-name-label {
  display: block;
  margin: 0 0 6px 2px;
  color: rgba(var(--v-theme-on-surface), 0.6);
  font-size: 11px;
  font-weight: 600;
  line-height: 1.4;
}

.playlist-name-input :deep(.v-field) {
  padding-inline: 12px 6px;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.08);
  background: rgba(var(--v-theme-on-surface), 0.035);
  transition: background 0.15s, border-color 0.15s, box-shadow 0.15s;
}

.playlist-name-input :deep(.v-field--focused) {
  border-color: rgba(var(--v-theme-primary), 0.5);
  background: rgb(var(--v-theme-surface));
  box-shadow: 0 0 0 3px rgba(var(--v-theme-primary), 0.08);
}

.playlist-name-input :deep(.v-field--error) {
  border-color: rgb(var(--v-theme-error));
}

.playlist-name-input :deep(.v-field__input) {
  min-height: 44px;
  padding-block: 10px;
  font-size: 14px;
  font-weight: 500;
}

.playlist-name-icon {
  margin-right: 6px;
  color: rgb(var(--v-theme-primary));
}

.playlist-name-save {
  // The global button truncation rule otherwise constrains this intrinsic grid slot.
  max-width: none !important;
  width: max-content;
  flex: 0 0 auto;
  height: 30px;
  padding-inline: 10px;
  font-size: 12px;
  letter-spacing: 0;
  text-transform: none;
}

.playlist-edit-toolbar :deep(.v-switch) {
  flex: 0 0 auto;
  margin-left: auto;
}

.playlist-edit-content {
  padding: 12px 20px 20px !important;
  background: rgba(var(--v-theme-on-surface), 0.025);
}

.playlist-edit-item {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.1);
  background: rgb(var(--v-theme-surface));
  transition: border-color 0.15s, background 0.15s;
}

.playlist-edit-item:hover {
  border-color: rgba(var(--v-theme-primary), 0.35);
  background: rgba(var(--v-theme-primary), 0.035);
}

.position {
  display: grid;
  place-items: center;
  min-width: 24px;
  height: 24px;
  border-radius: 6px;
  color: rgb(var(--v-theme-primary));
  background: rgb(var(--v-theme-surface));
  font-size: 12px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.playlist-item-name {
  min-width: 0;
  font-size: 13px;
  font-weight: 500;
  line-height: 1.4;
  overflow-wrap: anywhere;
}

.playlist-item-thumb {
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.btn-draggable {
  cursor: grab;
  color: rgba(var(--v-theme-on-surface), 0.5);
  touch-action: none;
}

@media (hover: hover) and (pointer: fine) {
  .playlist-edit-item .v-card-actions {
    opacity: 0;
    transition: opacity 0.15s;
  }

  .playlist-edit-item:hover .v-card-actions,
  .playlist-edit-item:focus-within .v-card-actions {
    opacity: 1;
  }
}

.btn-draggable:active { cursor: grabbing; }
.ghost { opacity: 0.35; }

.videos-list {
  display: flex;
  flex-direction: column;
  gap: 5px;

  .playlist-edit-item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 10px;
  }

  .position { flex: 0 0 24px; background: transparent; color: rgba(var(--v-theme-on-surface), 0.45); }

  .playlist-item-thumb {
    flex: 0 0 80px;
    width: 80px;
    height: 45px;
    border-radius: 6px;
  }

  .playlist-item-name { flex: 1; }
  .v-card-actions { flex: 0 0 auto; gap: 2px; min-height: 0; padding: 0; }
}

.videos-grid {
  display: grid;
  gap: 10px;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  align-items: start;

  .playlist-edit-item { position: relative; }
  .position { position: absolute; left: 8px; top: 8px; z-index: 1; }
  .playlist-item-name {
    padding: 10px 10px 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    min-height: 46px;
  }
  .v-card-actions { min-height: 36px; gap: 2px; padding: 2px 6px 6px; }
}

@media (max-width: 600px) {
  .playlist-edit-toolbar { flex-wrap: wrap; gap: 8px; padding: 12px; }
  .playlist-name-form { flex-basis: 100%; }
  .playlist-edit-content { padding: 12px !important; }
  .videos-list {
    .playlist-edit-item { gap: 8px; padding: 6px; }
    .position { display: none; }
    .playlist-item-thumb { flex-basis: 56px; width: 56px; height: 36px; }
    .playlist-item-name { font-size: 12px; }
    .v-card-actions { gap: 0; }
  }
}
</style>
