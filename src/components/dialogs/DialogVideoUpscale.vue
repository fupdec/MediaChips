<template>
  <v-dialog :model-value="dialogs.videoUpscale.show" width="760" persistent>
    <DialogBrowseFolder
      v-if="showBrowseDialog"
      v-model="showBrowseDialog"
      :initial-path="destination"
      :z-index="2700"
      persistent
      @confirm="onDestinationSelected"
    />
    <v-card rounded="xl">
      <DialogHeader
        :header="t('video_upscale.title')"
        icon="image-auto-adjust"
        :buttons="headerButtons"
        closable
        @close="close"
      />
      <v-card-text>
        <div class="text-caption text-medium-emphasis mb-3">{{ t('video_upscale.local_hint') }}</div>
        <template v-if="!job">
          <div class="text-subtitle-2 mb-1">{{ t('video_upscale.mode') }}</div>
          <v-btn-toggle v-model="mode" mandatory divided density="comfortable" color="primary" class="mb-1">
            <v-btn value="fast">{{ t('video_upscale.mode_fast') }}</v-btn>
            <v-btn value="quality">{{ t('video_upscale.mode_quality') }}</v-btn>
          </v-btn-toggle>
          <div class="text-caption text-medium-emphasis mb-3">{{ mode === 'fast' ? t('video_upscale.mode_fast_hint') : t('video_upscale.mode_quality_hint') }}</div>

          <div class="text-subtitle-2 mb-1">{{ t('video_upscale.scale') }}</div>
          <v-btn-toggle v-model="scale" mandatory divided density="comfortable" color="primary" class="mb-3">
            <v-btn v-for="value in VIDEO_UPSCALE_SCALES" :key="value" :value="value">{{ value }}×</v-btn>
          </v-btn-toggle>
          <div v-if="resolutionText" class="text-body-2 mb-3">{{ resolutionText }}</div>

          <v-select v-model="codec" :label="t('video_conversion.codec')" :items="codecItems" item-title="title" item-value="value" />
          <v-text-field
            v-model="destination"
            :label="t('video_upscale.destination')"
            :hint="t('video_upscale.destination_hint')"
            persistent-hint
            clearable
          >
            <template #append-inner>
              <v-btn
                icon="mdi-folder-search-outline"
                variant="text"
                size="small"
                :aria-label="t('video_conversion.choose_folder')"
                :title="t('video_conversion.choose_folder')"
                @click.stop="openDestinationBrowser"
              />
            </template>
          </v-text-field>
          <v-checkbox v-model="addToLibrary" :label="t('video_upscale.add_to_library')" color="primary" hide-details class="mb-2" />
          <div v-if="engine && !engine.installed" class="text-caption text-medium-emphasis mb-1">{{ t('video_upscale.engine_missing', {size: engine.downloadSizeMb}) }}</div>
          <div class="text-caption text-warning">{{ t('video_upscale.slow_warning') }}</div>
        </template>
        <template v-else>
          <v-progress-linear :model-value="overallProgress" color="primary" class="mb-2" />
          <v-list density="compact">
            <v-list-item v-for="entry in job.items" :key="entry.id" :title="entry.outputPath || entry.path">
              <template #subtitle>
                <span>{{ entryText(entry) }}</span>
                <span v-if="entry.error">: {{ entry.error }}</span>
                <span v-if="entry.warning"> — {{ entry.warning }}</span>
              </template>
            </v-list-item>
          </v-list>
          <div v-if="!finished" class="text-caption text-medium-emphasis">{{ t('video_upscale.background_hint') }}</div>
        </template>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import {useDialogsStore} from '@/stores/dialogs'
import {typedApi} from '@/services/typedApi'
import {useNotificationsStore} from '@/stores/notifications'
import {notifyMediaAdded} from '@/composable/mediaAddedSync'
import {VIDEO_UPSCALE_SCALES, computeUpscaleOutputSize, type VideoUpscaleCodec, type VideoUpscaleMode, type VideoUpscaleScale} from '@shared/videoUpscale'
import type {VideoUpscaleEngineStatus, VideoUpscaleJobResponse} from '@shared/api/payloads'

type Entry = VideoUpscaleJobResponse['items'][number]

const {t} = useI18n()
const dialogs = useDialogsStore()
const notifications = useNotificationsStore()
const mode = ref<VideoUpscaleMode>('fast')
const scale = ref<VideoUpscaleScale>(2)
const codec = ref<VideoUpscaleCodec>('h264')
const destination = ref('')
const addToLibrary = ref(true)
const showBrowseDialog = ref(false)
const engine = ref<VideoUpscaleEngineStatus | null>(null)
const job = ref<VideoUpscaleJobResponse | null>(null)
const starting = ref(false)
const cancelling = ref(false)
let timer: ReturnType<typeof setInterval> | null = null

const codecItems = [
  {title: t('video_conversion.codec_h264'), value: 'h264'},
  {title: t('video_conversion.codec_hevc'), value: 'hevc'},
]
const finished = computed(() => Boolean(job.value && ['done', 'cancelled', 'error'].includes(job.value.status)))
const headerButtons = computed(() => {
  if (job.value && !finished.value) return [{icon: 'stop-circle-outline', text: t('video_upscale.cancel'), color: 'warning', outlined: true, disabled: cancelling.value, action: cancel}]
  if (!job.value) return [{icon: 'play', text: t('video_upscale.start'), color: 'primary', disabled: starting.value || !dialogs.videoUpscale.items.length, action: start}]
  return [{icon: 'check', text: t('common.close'), color: 'primary', action: close}]
})
const resolutionText = computed(() => {
  const item = dialogs.videoUpscale.items.length === 1 ? dialogs.videoUpscale.items[0] : null
  const width = Number(item?.width) || 0
  const height = Number(item?.height) || 0
  if (!width || !height) return ''
  const output = computeUpscaleOutputSize(width, height, scale.value)
  return `${t('video_upscale.input_resolution')}: ${width} × ${height} → ${t('video_upscale.output_resolution')}: ${output.width} × ${output.height}`
})
const overallProgress = computed(() => {
  const items = job.value?.items || []
  return items.length ? items.reduce((sum, item) => sum + (item.progress || 0), 0) / items.length : 0
})

function formatEta(seconds: number) {
  const value = Math.max(0, Math.round(seconds))
  if (value < 60) return t('video_conversion.eta_seconds', {seconds: value})
  return t('video_conversion.eta_minutes', {minutes: Math.floor(value / 60), seconds: value % 60})
}
function entryText(entry: Entry) {
  const parts = [t(`video_upscale.status_${entry.status}`)]
  if (entry.status === 'downloading' && entry.downloadPercent != null) parts.push(`${entry.downloadPercent}%`)
  if (entry.status === 'running' && entry.framesTotal) parts.push(t('video_upscale.frames', {done: entry.framesDone || 0, total: entry.framesTotal}))
  if (entry.status === 'running' && entry.etaSeconds != null) parts.push(formatEta(entry.etaSeconds))
  return parts.join(' · ')
}
function openDestinationBrowser() {
  // Defer opening so the parent dialog does not treat the nested picker as an outside click.
  window.setTimeout(() => { showBrowseDialog.value = true }, 0)
}
function onDestinationSelected(paths: string[]) {
  if (paths[0]) destination.value = paths[0]
}
function stopPolling() {
  if (timer) clearInterval(timer)
  timer = null
}
async function start() {
  if (starting.value) return
  starting.value = true
  try {
    const response = await typedApi.upscaleVideos({
      items: dialogs.videoUpscale.items.map((item) => ({id: Number(item.id), path: String(item.path)})),
      options: {mode: mode.value, scale: scale.value, codec: codec.value, destination: destination.value?.trim() || undefined, addToLibrary: addToLibrary.value},
    })
    job.value = response.data
    timer = setInterval(() => { void poll() }, 1000)
  } catch (error) {
    notifications.setNotification({type: 'error', title: t('video_upscale.title'), text: error instanceof Error ? error.message : String(error)})
  } finally { starting.value = false }
}
async function poll() {
  if (!job.value?.id) return
  try {
    const response = await typedApi.getUpscaleJob(job.value.id)
    if (response.data) job.value = response.data
    if (!finished.value) return
    stopPolling()
    const items = job.value.items
    const added = items.map((item) => Number(item.mediaId)).filter((id) => id > 0)
    if (added.length) notifyMediaAdded(added)
    const done = items.filter((item) => item.status === 'done').length
    const errors = items.filter((item) => item.status === 'error').length
    notifications.setNotification({
      type: errors ? 'error' : job.value.status === 'cancelled' ? 'warning' : 'success',
      title: t('video_upscale.title'),
      text: t('video_upscale.finished', {done, errors}),
    })
  } catch (error) {
    stopPolling()
    notifications.setNotification({type: 'error', title: t('video_upscale.title'), text: error instanceof Error ? error.message : String(error)})
  }
}
async function cancel() {
  if (!job.value || cancelling.value) return
  cancelling.value = true
  try { await typedApi.cancelUpscale(job.value.id) } finally { cancelling.value = false }
}
function close() {
  stopPolling()
  dialogs.closeVideoUpscale()
}
onMounted(async () => {
  try { engine.value = (await typedApi.getUpscaleEngineStatus()).data } catch { engine.value = null }
})
onBeforeUnmount(stopPolling)
</script>
