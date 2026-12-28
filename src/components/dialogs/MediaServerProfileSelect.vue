<template>
  <div class="media-server-profile-select">
    <v-select :model-value="selected?.baseUrl" :items="profiles" item-title="baseUrl" item-value="baseUrl"
              :label="t('sources.media_servers.saved_profiles')" :disabled="disabled || removing"
              variant="outlined" density="compact" rounded="lg" hide-details
              @update:model-value="emit('select', $event)" />
    <v-btn v-if="selected" size="small" variant="text" rounded="lg" icon="mdi-delete-outline"
           :aria-label="t('sources.remove_connection')" v-tooltip:top="t('sources.remove_connection')"
           :disabled="disabled" :loading="removing" @click="askRemoval" />
    <DialogConfirm v-model:dialog="confirmRemoval" variant="delete" @confirm="confirmed">
      {{ t('sources.remove_connection_confirm', {name: target?.baseUrl || ''}) }}
    </DialogConfirm>
  </div>
</template>

<script setup lang="ts">
import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogConfirm from './DialogConfirm.vue'
import {setNotification} from '@/services/notificationService'
import type {MediaServerProfile} from '@/composable/useMediaServerProfiles'

const props = defineProps<{
  profiles: MediaServerProfile[]
  selected?: MediaServerProfile
  disabled?: boolean
  remove: (id: string) => Promise<void>
}>()
const emit = defineEmits<{select: [baseUrl: string]}>()
const {t} = useI18n()
const confirmRemoval = ref(false)
const removing = ref(false)
// Fixed when the dialog opens, so the deleted server is always the one named in it.
const target = ref<MediaServerProfile>()

function askRemoval() {
  target.value = props.selected
  confirmRemoval.value = true
}

async function confirmed() {
  const profile = target.value
  if (!profile || removing.value || props.disabled) return
  removing.value = true
  try {
    const wasSelected = props.selected?.id === profile.id
    await props.remove(profile.id)
    if (wasSelected) emit('select', '')
  } catch (error) {
    setNotification({type: 'error', text: (error as Error)?.message || String(error)})
  } finally {
    removing.value = false
  }
}
</script>

<style scoped>
.media-server-profile-select {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}
.media-server-profile-select > .v-select { min-width: 0; }
</style>
