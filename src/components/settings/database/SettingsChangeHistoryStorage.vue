<template>
  <div class="history-storage">
    <v-icon icon="mdi-database-outline" size="16" aria-hidden="true"/>
    <div class="history-storage__copy">
      <span v-if="storage === null">{{ t('change_history.storage_loading') }}</span>
      <span v-else-if="!storage.rows">{{ t('change_history.storage_empty') }}</span>
      <span v-else>{{ t('change_history.storage', {count: storage.rows.toLocaleString(locale), size: getReadableFileSize(storage.bytes)}) }}</span>
      <span class="history-storage__hint">{{ t('change_history.storage_limit_hint', {limit: (storage?.maxRows ?? 0).toLocaleString(locale)}) }}</span>
    </div>
    <v-btn
      variant="outlined"
      color="error"
      size="small"
      rounded="lg"
      prepend-icon="mdi-delete-sweep-outline"
      :disabled="!storage?.rows || clearing"
      :loading="clearing"
      @click="confirmClear"
    >
      {{ t('change_history.clear') }}
    </v-btn>
  </div>
</template>

<script setup lang="ts">
import {onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import type {HistoryStorage} from '@shared/changeHistory'
import {typedApi} from '@/services/typedApi'
import {useDialogsStore} from '@/stores/dialogs'
import {setNotification} from '@/services/notificationService'
import {getApiErrorMessage} from '@/types/vue'
import {getReadableFileSize} from '@/services/formatUtils'

const {t, locale} = useI18n()
const dialogsStore = useDialogsStore()
const storage = ref<HistoryStorage | null>(null)
const clearing = ref(false)

async function load() {
  try {
    storage.value = (await typedApi.getChangeHistoryStorage()).data
  } catch {
    storage.value = null
  }
}

function confirmClear() {
  if (!storage.value?.rows || clearing.value) return
  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.checkBox2 = false
  dialogsStore.confirm.checkBoxText = ''
  dialogsStore.confirm.checkBox2Text = ''
  dialogsStore.confirm.checkBox2RequiresPrimary = false
  dialogsStore.confirm.notice = ''
  dialogsStore.confirm.noticeActionText = ''
  dialogsStore.confirm.noticeAction = null
  dialogsStore.confirm.confirmText = t('change_history.clear')
  dialogsStore.confirm.text = t('change_history.clear_confirm', {count: storage.value.rows.toLocaleString(locale.value)})
  dialogsStore.confirm.action = () => { void clear() }
  dialogsStore.confirm.show = true
}

async function clear() {
  clearing.value = true
  try {
    await typedApi.clearChangeHistory()
    setNotification({type: 'success', text: t('change_history.clear_done')})
  } catch (error) {
    setNotification({type: 'error', text: getApiErrorMessage(error, t('change_history.clear_error'))})
  } finally {
    clearing.value = false
    await load()
  }
}

onMounted(load)
</script>

<style scoped>
.history-storage {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 12px;
  font-size: 13px;
}

.history-storage > .v-icon {
  opacity: 0.7;
  flex-shrink: 0;
}

.history-storage__copy {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.history-storage__hint {
  opacity: 0.7;
  font-size: 12px;
}

@media (max-width: 600px) {
  .history-storage { flex-wrap: wrap; }
  .history-storage .v-btn { width: 100%; }
}
</style>
