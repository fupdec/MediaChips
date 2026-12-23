<template>
  <v-dialog
    v-if="dialog"
    :model-value="dialogLocal"
    @update:model-value="onToggle"
    :fullscreen="smAndDown"
    scrollable
    width="600"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="playlist-plus"
        :dirty="dirty"
        @close="requestClose"
        :header="t('playlists.new_playlist')"
        :buttons="buttons"
        closable
      />

      <v-form
        v-model="valid"
        ref="form"
        @submit.prevent="addPlaylist"
      >
        <v-card-text class="pa-4">
          <v-text-field
            v-model="name"
            :rules="[nameRules]"
            :placeholder="t('playlists.playlist_name')"
            variant="outlined"
            density="comfortable"
            rounded="lg"
            autofocus
          ></v-text-field>
        </v-card-text>
      </v-form>
    </v-card>

    <DialogUnsaved v-model="unsavedConfirm" @discard="discard" />
  </v-dialog>
</template>

<script setup lang="ts">
import {ref, computed, watch} from 'vue';
import type {PropType} from 'vue';
import type {VFormInstance} from '@/types/vue';
import {useI18n} from 'vue-i18n';
import {useDisplay} from 'vuetify';
import {addMediaToPlaylist, notifyPlaylistAdd} from '@/services/playlistAddMedia'
import {typedApi} from '@/services/typedApi';
import {validateName} from '@/services/formatUtils';
import {setNotification} from '@/services/notificationService';
import {notifyRequestError} from '@/services/requestErrorNotice';
import DialogHeader from '@/components/elements/DialogHeader.vue';
import DialogUnsaved from '@/components/dialogs/DialogUnsaved.vue';
import {useUnsavedGuard} from '@/composable/useUnsavedGuard';
import {useItemsStore} from '@/stores/items';
import {reloadPlaylistsCatalog} from '@/composable/appCatalogs';

const props = defineProps({
  dialog: Boolean,
  mediaIds: {
    type: Array as PropType<number[]>,
    default: () => [],
  },
});

const emit = defineEmits(['close', 'add']);

const {smAndDown} = useDisplay()
const itemsStore = useItemsStore()
const {t} = useI18n()

const dialogLocal = ref(props.dialog);
const name = ref('');
const valid = ref(false);
const saving = ref(false);
const form = ref<VFormInstance>(null);

const buttons = computed(() => [{
  icon: "plus",
  text: t('common.add'),
  color: "success",
  variant: "flat",
  shortcut: "mod+s",
  loading: saving.value,
  action: () => {
    addPlaylist();
  },
}]);

// Следим за изменением props.dialog и синхронизируем с локальной переменной
watch(() => props.dialog, (newVal) => {
  dialogLocal.value = newVal;
  if (newVal) name.value = '';
});

// Следим за изменением dialogLocal и эмитим событие при закрытии
watch(dialogLocal, (newVal) => {
  if (!newVal) {
    close();
  }
});

const addPlaylist = async () => {
  if (saving.value) return;
  await form.value?.validate();
  if (!valid.value || saving.value) return;

  saving.value = true;
  try {
    const res = await typedApi.createPlaylist({
      name: name.value,
    });

    const playlistName = name.value
    const playlistId = res.data?.id

    if (playlistId && props.mediaIds.length > 0) {
      const mediaIds = [...props.mediaIds]
      const result = await addMediaToPlaylist(playlistId, mediaIds)
      if (result.failedIds.length) {
        notifyPlaylistAdd(result, {
          title: t('playlists.create_playlist'),
          name: res.data?.name || playlistName,
          t: (key, params) => t(key, params),
        })
      } else {
        itemsStore.isSelect = false
        setNotification({
          type: 'success',
          title: t('playlists.create_playlist'),
          text: t('playlists.created_and_added', {
            name: res.data?.name || playlistName,
            count: result.added,
          }),
        })
      }
    }

    name.value = '';
    void reloadPlaylistsCatalog()

    emit("add", playlistId);
  } catch (e) {
    console.log(e);
    void notifyRequestError(e);
  } finally {
    saving.value = false;
  }
};

const nameRules = (value: string) => {
  const result = validateName(value)
  return result === true ? true : t(result)
};

const close = () => {
  emit("close");
};

const {dirty, confirmOpen: unsavedConfirm, requestClose, discard, onToggle} = useUnsavedGuard({
  snapshot: () => name.value || '',
  close,
  busy: () => saving.value,
});
</script>