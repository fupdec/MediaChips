<template>
  <v-btn
    variant="text" size="small"
    icon
    :color="job ? 'primary' : hasCopy ? (status?.state === 'ready' ? 'success' : 'warning') : undefined"
    :loading="pending" :disabled="pending"
    v-tooltip:top="label" :aria-label="label"
    @click="job ? cancel() : !hasCopy && save()"
  >
    <v-progress-circular v-if="job" :size="21" :width="2" :indeterminate="!status?.size"
      :model-value="status?.size ? Math.min(100, job.processed / status.size * 100) : 0">
      <v-icon size="14">mdi-close</v-icon>
    </v-progress-circular>
    <v-icon v-else>{{ hasCopy ? 'mdi-download-circle-outline' : 'mdi-download' }}</v-icon>
    <v-menu v-if="hasCopy && !job" activator="parent" location="bottom end">
      <v-list density="compact">
        <v-list-subheader :title="status?.state === 'ready' ? t('sources.offline.verified_hint') : undefined">{{ label }}</v-list-subheader>
        <v-list-item :title="t(status?.state === 'ready' ? 'sources.offline.verify' : 'sources.offline.save')" @click="save" />
        <v-list-item :title="t('sources.offline.remove')" @click="remove" />
      </v-list>
    </v-menu>
    <v-snackbar :model-value="!!(error || notice)" role="status" @update:model-value="error = ''; notice = ''">
      {{ error || notice }}
      <template #actions>
        <v-btn icon="mdi-close" size="small" variant="text" :aria-label="t('common.close')" @click="error = ''; notice = ''" />
      </template>
    </v-snackbar>
  </v-btn>
</template>
<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue'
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
const hasCopy = computed(() => status.value && status.value.state !== 'absent')
const label = computed(() => {
  if (job.value) return t('sources.offline.downloading', {size: (job.value.processed / 1024 ** 2).toFixed(1)}) + ' · ' + t('common.cancel')
  if (hasCopy.value && status.value) return t('sources.offline.' + status.value.state) + ' · ' + (status.value.size / 1024 ** 2).toFixed(1) + ' MB'
  return t('sources.offline.save')
})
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
