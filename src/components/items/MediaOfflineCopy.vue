<template>
  <div class="media-offline-copy">
    <div class="media-offline-copy__toolbar">
      <div v-if="status?.state !== 'absent' && status" class="media-offline-copy__chip-row">
        <v-chip size="x-small" :color="status.state === 'ready' ? 'success' : 'warning'">
          {{ t('sources.offline.' + status.state) }} · {{ (status.size / 1024 ** 2).toFixed(1) }} MB
        </v-chip>
        <v-icon
          v-if="status.state === 'ready'"
          size="14"
          :title="t('sources.offline.verified_hint')"
          :aria-label="t('sources.offline.verified_hint')"
          tabindex="0"
        >mdi-information-outline</v-icon>
      </div>
      <div class="media-offline-copy__actions">
        <v-btn
          class="media-offline-copy__primary"
          size="x-small"
          color="primary"
          variant="flat"
          prepend-icon="mdi-download"
          :loading="pending"
          :disabled="pending || !!job"
          @click="save"
        >
          {{ t(status?.state === 'ready' ? 'sources.offline.verify' : 'sources.offline.save') }}
        </v-btn>
        <v-btn
          v-if="status && status.state !== 'absent'"
          class="media-offline-copy__secondary"
          size="x-small"
          variant="text"
          :disabled="pending || !!job"
          @click="remove"
        >{{ t('sources.offline.remove') }}</v-btn>
        <v-btn
          v-if="job"
          class="media-offline-copy__secondary"
          size="x-small"
          variant="text"
          :disabled="pending"
          @click="cancel"
        >{{ t('common.cancel') }}</v-btn>
      </div>
    </div>
    <div v-if="job || error || notice" class="media-offline-copy__status" role="status">
      <template v-if="job">
        <v-progress-linear
          :model-value="status?.size ? Math.min(100, job.processed / status.size * 100) : 0"
          :indeterminate="!status?.size"
          color="primary"
          height="4"
          rounded
        />
        <span>{{ t('sources.offline.downloading', {size: (job.processed / 1024 ** 2).toFixed(1)}) }}</span>
      </template>
      <span v-if="error" class="media-offline-copy__error text-warning" role="alert" :title="error">
        <v-icon size="14" aria-hidden="true">mdi-alert-circle-outline</v-icon>{{ error }}
      </span>
      <span v-else-if="notice">{{ notice }}</span>
    </div>
  </div>
</template>
<script setup lang="ts">
import {onBeforeUnmount, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {sourceCatalogApi as api} from '@/services/typedApi/sourceCatalog'
import type {OfflineStatus, SourceJob} from '@shared/sourceCatalog'
const props = defineProps<{mediaId: number}>()
const {t, te} = useI18n()
const app = useAppStore()
const status = ref<OfflineStatus>()
const job = ref<SourceJob>()
const pending = ref(false)
const error = ref('')
const notice = ref('')
let generation = 0
let timer: ReturnType<typeof setTimeout> | undefined
const errorText = (code?: string) => code && te(`sources.update_errors.${code}`) ? t(`sources.update_errors.${code}`) : t('sources.update_errors.failed')
async function load(current: number) {
  const [copy, jobs] = await Promise.all([api.offline(props.mediaId), api.jobs()])
  if (current !== generation) return
  status.value = copy.data
  job.value = jobs.data.find(row => row.kind === 'offline' && row.targetId === String(props.mediaId) && row.state === 'running')
  if (job.value) poll(current)
}
function poll(current: number) {
  clearTimeout(timer)
  timer = setTimeout(async () => {
    if (!job.value || current !== generation) return
    try {
      const {data} = await api.job(job.value.id)
      if (current !== generation) return
      if (data.state === 'running') { job.value = data; poll(current); return }
      job.value = undefined
      if (data.state === 'failed') error.value = errorText(data.error)
      else notice.value = t(data.state === 'completed' ? 'sources.offline.saved' : 'sources.refresh.cancelled')
      await load(current)
    } catch { if (current === generation) { error.value = errorText(); poll(current) } }
  }, 1500)
}
async function action(run: (current: number) => Promise<void>) {
  const current = generation
  pending.value = true; error.value = ''; notice.value = ''
  try { await run(current) } catch (err) {
    if (current === generation) error.value = errorText((err as {response?: {data?: {code?: string}}})?.response?.data?.code)
  } finally { if (current === generation) pending.value = false }
}
const save = () => action(async current => { const {data} = await api.saveOffline(props.mediaId); if (current === generation) { job.value = data; poll(current) } })
const remove = () => action(async current => { await api.removeOffline(props.mediaId); await load(current) })
const cancel = () => action(async () => { if (job.value) await api.cancel(job.value.id) })
watch([() => props.mediaId, () => app.dbPath, () => app.localhost], async () => {
  const current = ++generation
  clearTimeout(timer); status.value = undefined; job.value = undefined; pending.value = false; error.value = ''; notice.value = ''
  try { await load(current) } catch { if (current === generation) error.value = errorText() }
}, {immediate: true})
onBeforeUnmount(() => { generation++; clearTimeout(timer) })
</script>

<style scoped>
.media-offline-copy {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  flex: 1 1 240px;
}
.media-offline-copy__toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 10px;
}
.media-offline-copy__chip-row {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.media-offline-copy__actions {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
}
.media-offline-copy__status {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border-radius: 10px;
  background: rgba(var(--v-theme-on-surface), .035);
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  font-size: .6875rem;
  line-height: 1.45;
  color: rgba(var(--v-theme-on-surface), .7);
}
.media-offline-copy__error {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.media-offline-copy .v-btn {
  height: 26px !important;
  min-height: 26px !important;
  padding: 0 9px !important;
  border-radius: 7px;
  font-size: .6875rem !important;
  text-transform: none;
  letter-spacing: 0;
  flex: 0 0 auto;
}
.media-offline-copy .v-btn :deep(.v-btn__content) { font-size: inherit; line-height: 1.2; }
.media-offline-copy .v-btn :deep(.v-icon) { font-size: 15px; }
.media-offline-copy .v-btn :deep(.v-btn__prepend) { margin-inline: 0 5px; }
.media-offline-copy__primary.v-btn { font-weight: 600; }
</style>
