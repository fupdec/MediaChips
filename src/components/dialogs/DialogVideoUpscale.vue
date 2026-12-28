<template>
  <AppDialog
    :model-value="dialogs.videoUpscale.show"
    :title="dialogTitle"
    :subtitle="dialogSubtitle"
    icon="image-auto-adjust"
    :buttons="headerButtons"
    :loading="!!starting"
    card-class="upscale-dialog"
    persistent
    @close="close"
  >
    <template #toolbar>
      <div v-if="job" class="upscale-hero upscale-hero--status" :style="accent(statusColor)">
        <v-progress-circular
          :model-value="statusProgress ?? 0"
          :indeterminate="active && statusProgress == null"
          :color="statusColor"
          size="56"
          width="5"
        >
          <span v-if="active && statusProgress != null" class="upscale-hero__percent">{{ Math.round(statusProgress) }}%</span>
          <v-icon v-else-if="!active" :icon="statusIcon" :color="statusColor" size="26" />
        </v-progress-circular>
        <div class="upscale-hero__text">
          <div class="upscale-hero__title">{{ statusTitle }}</div>
          <div v-for="line in statusLines" :key="line" class="upscale-hero__line">{{ line }}</div>
        </div>
      </div>
      <div v-else class="upscale-hero">
        <div class="upscale-hero__icon"><v-icon icon="mdi-video-outline" size="22" /></div>
        <div class="upscale-hero__text">
          <div class="upscale-hero__title text-truncate" :title="sourceTitle">{{ sourceTitle }}</div>
          <div v-if="inputSize" class="upscale-hero__resolution">
            <span>{{ inputSize.width }} × {{ inputSize.height }}</span>
            <v-icon icon="mdi-arrow-right" size="14" />
            <strong>{{ outputSize(scale) }}</strong>
          </div>
        </div>
        <v-chip
          v-if="engine"
          size="small"
          variant="tonal"
          :color="engine.installed ? 'success' : 'info'"
          :prepend-icon="engine.installed ? 'mdi-check-circle-outline' : 'mdi-download-outline'"
        >
          {{ engine.installed ? t('video_upscale.engine_ready') : t('video_upscale.engine_download', {size: engine.downloadSizeMb}) }}
          <v-tooltip v-if="!engine.installed" activator="parent" location="bottom" max-width="300">
            {{ t('video_upscale.engine_missing', {size: engine.downloadSizeMb}) }}
          </v-tooltip>
        </v-chip>
      </div>
    </template>

    <DialogBrowseFolder
      v-if="showBrowseDialog"
      v-model="showBrowseDialog"
      :initial-path="destination"
      :z-index="2700"
      persistent
      @confirm="onDestinationSelected"
    />

    <template v-if="job">
      <div class="upscale-items">
        <div v-for="entry in job.items" :key="entry.id" class="upscale-item" :class="`upscale-item--${entry.status}`">
          <div class="upscale-item__icon" :style="accent(entryColor(entry) || 'on-surface')">
            <v-icon :icon="entryIcon(entry)" size="18" />
          </div>
          <div class="upscale-item__body">
            <div class="upscale-item__name" :title="formatDisplayPath(entry.outputPath || entry.path)">{{ fileName(formatDisplayPath(entry.outputPath || entry.path)) }}</div>
            <div class="upscale-item__meta">
              {{ upscaleEntryText(entry, t) }}<template v-if="entryResolution(entry)"> · {{ entryResolution(entry) }}</template>
            </div>
            <v-progress-linear
              v-if="['downloading', 'running', 'encoding'].includes(entry.status)"
              :model-value="entry.status === 'downloading' ? entry.downloadPercent ?? 0 : entry.progress"
              :indeterminate="entry.status === 'encoding' || (entry.status === 'downloading' && entry.downloadPercent == null)"
              :color="entry.status === 'downloading' ? 'info' : 'primary'"
              height="4"
              rounded
              class="mt-2"
            />
            <div v-if="entry.error" class="upscale-item__message text-error">{{ entry.error }}</div>
            <div v-if="entry.warning" class="upscale-item__message text-warning">{{ entry.warning }}</div>
          </div>
          <div v-if="entry.status === 'done' && entry.outputPath && canOpenFiles" class="upscale-item__actions">
            <v-btn
              prepend-icon="mdi-play-circle-outline"
              variant="tonal"
              color="primary"
              size="small"
              rounded="lg"
              @click="openFile(entry.outputPath)"
            >{{ t('video_upscale.open_file') }}</v-btn>
            <v-btn
              icon="mdi-folder-open-outline"
              variant="text"
              size="small"
              :aria-label="t('player.trim.open_folder')"
              :title="t('player.trim.open_folder')"
              @click="openFile(entry.outputPath, true)"
            />
          </div>
        </div>
      </div>

      <div v-if="active" class="upscale-note mt-4">
        <v-icon icon="mdi-bell-outline" size="16" />
        <span>{{ t('video_upscale.background_hint') }}</span>
      </div>
    </template>

    <div v-else class="upscale-settings">
      <SettingsGroupPanel :spaced="false">
        <div class="upscale-heading">
          <v-icon icon="mdi-auto-fix" size="18" />
          <span>{{ t('video_upscale.section_processing') }}</span>
        </div>

        <div class="upscale-label">{{ t('video_upscale.mode') }}</div>
        <div class="upscale-modes" role="radiogroup" :aria-label="t('video_upscale.mode')">
          <button
            v-for="option in modeOptions"
            :key="option.value"
            type="button"
            role="radio"
            class="upscale-mode"
            :class="{'is-selected': modeCard === option.value}"
            :aria-checked="modeCard === option.value"
            :tabindex="modeCard === option.value ? 0 : -1"
            @click="selectModeCard(option.value)"
            @keydown="moveMode"
          >
            <span class="upscale-mode__icon"><v-icon :icon="option.icon" size="20" /></span>
            <span class="upscale-mode__text">
              <span class="upscale-mode__title">{{ option.title }}</span>
              <span class="upscale-mode__hint">{{ option.hint }}</span>
            </span>
            <span v-if="option.model" class="upscale-mode__model">
              <span class="upscale-mode__name">{{ option.model.name }}</span>
              <span class="upscale-mode__size">{{ option.model.size }}</span>
              <span class="upscale-mode__status" :class="{'is-installed': option.model.installed}">
                <v-icon :icon="option.model.installed ? 'mdi-check-circle' : 'mdi-cloud-download-outline'" size="14" />
                {{ t(option.model.installed ? 'video_upscale.model_installed' : 'video_upscale.model_not_installed') }}
              </span>
            </span>
          </button>
        </div>

        <div v-if="modeCard === 'other'" class="upscale-other">
          <p class="upscale-hint">{{ t('video_upscale.other_hint') }}</p>
          <UpscaleModelCatalogList
            selectable
            :selected="mode === 'catalog' ? catalogModel : null"
            :exclude="defaultModelKeys"
            @select="selectCatalogModel"
          />
          <div class="upscale-label">{{ t('upscale_models.custom_title') }}</div>
          <div v-if="validCustomModels.length" class="upscale-custom-list" role="radiogroup" :aria-label="t('upscale_models.custom_title')">
            <button
              v-for="model in validCustomModels"
              :key="model.id"
              type="button"
              role="radio"
              class="upscale-custom-item"
              :class="{'is-selected': mode === 'custom' && customModel === model.id}"
              :aria-checked="mode === 'custom' && customModel === model.id"
              @click="selectCustomModel(model.id)"
            >
              <v-icon :icon="mode === 'custom' && customModel === model.id ? 'mdi-radiobox-marked' : 'mdi-radiobox-blank'" size="20" />
              <span class="upscale-custom-item__name">{{ model.id }}</span>
              <span class="upscale-custom-item__meta">{{ t('upscale_models.model_meta', {scale: model.scale, size: formatModelSizeMb(model.sizeBytes)}) }}</span>
            </button>
          </div>
          <p class="upscale-hint mt-1 mb-0">{{ validCustomModels.length ? t('video_upscale.custom_model_hint') : t('video_upscale.custom_model_empty') }}</p>
        </div>

        <div class="upscale-label">{{ t('video_upscale.scale') }}</div>
        <SettingsSegmentedControl v-model="scale" :label="t('video_upscale.scale')" :items="scaleItems" class="upscale-segmented" />
      </SettingsGroupPanel>

      <SettingsGroupPanel :spaced="false">
        <div class="upscale-heading">
          <v-icon icon="mdi-content-save-outline" size="18" />
          <span>{{ t('video_upscale.output') }}</span>
        </div>

        <div class="upscale-row">
          <div class="upscale-label upscale-label--inline">{{ t('video_conversion.codec') }}</div>
          <SettingsSegmentedControl v-model="codec" :label="t('video_conversion.codec')" :items="codecItems" compact />
        </div>

        <v-text-field
          v-model="destination"
          :label="t('video_upscale.destination')"
          :placeholder="t('video_upscale.destination_hint')"
          prepend-inner-icon="mdi-folder-outline"
          variant="outlined"
          density="compact"
          rounded="lg"
          persistent-placeholder
          clearable
          hide-details
          class="mt-3"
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

        <v-switch
          v-model="addToLibrary"
          :label="t('video_upscale.add_to_library')"
          color="primary"
          density="compact"
          inset
          hide-details
          class="upscale-switch"
        />
      </SettingsGroupPanel>

      <SettingsGroupPanel :spaced="false" class="upscale-trial">
        <div class="upscale-heading">
          <v-icon icon="mdi-flask-outline" size="18" color="secondary" />
          <span>{{ t('video_upscale.preview_title') }}</span>
        </div>
        <p class="upscale-hint">{{ t('video_upscale.preview_hint') }}</p>
        <p v-if="items.length > 1" class="upscale-hint">{{ t('video_upscale.preview_first', {name: fileName(formatDisplayPath(String(items[0].path)))}) }}</p>
        <div class="upscale-trial__controls">
          <SettingsSegmentedControl v-model="previewSeconds" :label="t('video_upscale.preview_title')" :items="previewItems" compact />
          <div class="upscale-trial__buttons">
            <v-btn
              color="secondary"
              variant="tonal"
              rounded="lg"
              prepend-icon="mdi-compare"
              :loading="loadingTestFrame"
              :disabled="!!starting || !items.length || !modelReady"
              @click="generateTestFrame()"
            >{{ t('video_upscale.test_frame') }}</v-btn>
            <v-btn
              color="secondary"
              variant="flat"
              rounded="lg"
              prepend-icon="mdi-flask-outline"
              :loading="starting === 'preview'"
              :disabled="!!starting || loadingTestFrame || !items.length || !modelReady"
              @click="launch(previewSeconds)"
            >{{ t('video_upscale.preview_start') }}</v-btn>
          </div>
        </div>

        <div v-if="testFrame" class="upscale-compare">
          <ImageCompareSlider
            :before-src="testFrame.originalDataUrl"
            :after-src="testFrame.upscaledDataUrl"
            :before-label="t('video_upscale.test_frame_original')"
            :after-label="t('video_upscale.test_frame_upscaled')"
            :before-meta="`${testFrame.inputWidth} × ${testFrame.inputHeight}`"
            :after-meta="`${testFrame.outputWidth} × ${testFrame.outputHeight}`"
            :aspect-ratio="testFrame.inputWidth / testFrame.inputHeight"
            :aria-label="t('video_upscale.test_frame')"
          />
          <div class="upscale-compare__bar">
            <span class="upscale-compare__meta">
              {{ t('video_upscale.test_frame_meta', {time: formatTimestamp(testFrame.timestampSeconds), elapsed: formatElapsed(testFrame.elapsedMs)}) }}
            </span>
            <div class="upscale-compare__actions">
              <v-btn
                v-if="testFrameStale"
                variant="tonal"
                color="primary"
                size="x-small"
                rounded="lg"
                prepend-icon="mdi-refresh"
                :loading="loadingTestFrame"
                :disabled="!!starting || !modelReady"
                @click="generateTestFrame(testFramePositionIndex)"
              >{{ t('video_upscale.test_frame_refresh') }}</v-btn>
              <v-btn
                variant="text"
                size="x-small"
                rounded="lg"
                prepend-icon="mdi-skip-next-outline"
                :loading="loadingTestFrame"
                :disabled="!!starting || !modelReady"
                @click="nextTestFrame"
              >{{ t('video_upscale.test_frame_another') }}</v-btn>
              <v-btn
                icon="mdi-close"
                variant="text"
                size="x-small"
                :aria-label="t('common.close')"
                :title="t('common.close')"
                @click="clearTestFrame"
              />
            </div>
          </div>
        </div>
      </SettingsGroupPanel>

      <div class="upscale-notes">
        <div class="upscale-note">
          <v-icon icon="mdi-shield-lock-outline" size="16" />
          <span>{{ t('video_upscale.local_hint') }}</span>
        </div>
        <div class="upscale-note upscale-note--warning">
          <v-icon icon="mdi-timer-sand" size="16" />
          <span>{{ t('video_upscale.slow_warning') }}</span>
        </div>
      </div>
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import AppDialog from '@/components/elements/AppDialog.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import ImageCompareSlider from '@/components/elements/ImageCompareSlider.vue'
import SettingsGroupPanel from '@/components/ui/SettingsGroupPanel.vue'
import SettingsSegmentedControl from '@/components/ui/SettingsSegmentedControl.vue'
import type {DialogHeaderButton} from '@/components/elements/dialogHeaderTypes'
import {useDialogsStore} from '@/stores/dialogs'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {isElectron} from '@/services/electronBridge'
import {openPath} from '@/services/shellService'
import {loadVideoUpscalePrefs, saveVideoUpscalePrefs} from '@/services/videoUpscalePrefs'
import {
  customUpscaleModels,
  customUpscaleModelsLoaded,
  formatModelSizeMb,
  loadCustomUpscaleModels,
  upscaleCatalogStatus,
} from '@/services/upscaleCustomModels'
import UpscaleModelCatalogList from '@/components/elements/UpscaleModelCatalogList.vue'
import {UPSCALE_DEFAULT_MODELS, UPSCALE_MODEL_CATALOG} from '@shared/upscaleModelCatalog'
import {
  cancelUpscaleJob,
  cancellingUpscaleJobs,
  fileName,
  formatPreviewLength,
  formatUpscaleEta,
  isUpscaleEntryFinalizing,
  isUpscaleJobActive,
  trackUpscaleJob,
  upscaleCurrentEntry,
  upscaleEntryText,
  upscaleJobProgress,
  upscaleJobs,
} from '@/services/videoUpscaleJobs'
import {
  VIDEO_UPSCALE_PREVIEW_SECONDS,
  VIDEO_UPSCALE_SCALES,
  computeUpscaleOutputSize,
  estimateFullUpscaleSeconds,
  isUpscaleOutputTooLarge,
  type VideoUpscaleCodec,
  type VideoUpscaleMode,
  type VideoUpscalePreviewSeconds,
  type VideoUpscaleScale,
} from '@shared/videoUpscale'
import type {VideoUpscaleEngineStatus, VideoUpscaleJobResponse, VideoUpscalePreviewFrameResponse} from '@shared/api/payloads'

type Entry = VideoUpscaleJobResponse['items'][number]

const {t} = useI18n()
const dialogs = useDialogsStore()
const prefs = loadVideoUpscalePrefs()
const mode = ref<VideoUpscaleMode>(prefs.mode)
const defaultModelKeys = Object.values(UPSCALE_DEFAULT_MODELS) as string[]
const catalogModel = ref(prefs.catalogModel || UPSCALE_MODEL_CATALOG.find((model) => !defaultModelKeys.includes(model.key))!.key)
const customModel = ref(prefs.customModel)
const scale = ref<VideoUpscaleScale>(prefs.scale)
const codec = ref<VideoUpscaleCodec>(prefs.codec)
const destination = ref(prefs.destination)
const addToLibrary = ref(prefs.addToLibrary)
const previewSeconds = ref<VideoUpscalePreviewSeconds>(prefs.previewSeconds)
const showBrowseDialog = ref(false)
const engine = ref<VideoUpscaleEngineStatus | null>(null)
const starting = ref<'full' | 'preview' | null>(null)
const TEST_FRAME_POSITIONS = [0.5, 0.25, 0.75, 0.15, 0.85] as const
const testFrame = ref<VideoUpscalePreviewFrameResponse | null>(null)
const testFramePositionIndex = ref(0)
const loadingTestFrame = ref(false)
let testFrameAbort: AbortController | null = null
const canOpenFiles = isElectron()

const items = computed(() => dialogs.videoUpscale.items)
const testFrameStale = computed(() => Boolean(testFrame.value && (
  testFrame.value.mode !== mode.value
  || testFrame.value.scale !== scale.value
  || (mode.value === 'catalog' && testFrame.value.catalogModel !== catalogModel.value)
  || (mode.value === 'custom' && testFrame.value.customModel !== customModel.value)
)))
const validCustomModels = computed(() => customUpscaleModels.value.filter((model) => model.valid))
const modelReady = computed(() => mode.value !== 'custom' || validCustomModels.value.some((model) => model.id === customModel.value))
const modelOptions = computed(() => {
  if (mode.value === 'catalog') return {mode: mode.value, catalogModel: catalogModel.value}
  if (mode.value === 'custom') return {mode: mode.value, customModel: customModel.value}
  return {mode: mode.value}
})
type ModeCard = 'fast' | 'quality' | 'other'
const modeCard = computed<ModeCard>(() => mode.value === 'fast' || mode.value === 'quality' ? mode.value : 'other')
/** "Other model" reopens on the last catalog or custom choice. */
const lastOtherMode = ref<'catalog' | 'custom'>(mode.value === 'custom' ? 'custom' : 'catalog')
function selectModeCard(card: ModeCard) {
  if (card !== 'other') mode.value = card
  else mode.value = lastOtherMode.value === 'custom' && validCustomModels.value.some((model) => model.id === customModel.value) ? 'custom' : 'catalog'
}
function selectCatalogModel(key: string) {
  catalogModel.value = key
  mode.value = 'catalog'
  lastOtherMode.value = 'catalog'
}
function selectCustomModel(id: string) {
  customModel.value = id
  mode.value = 'custom'
  lastOtherMode.value = 'custom'
}
const single = computed(() => items.value.length === 1 ? items.value[0] : null)
const job = computed(() => dialogs.videoUpscale.jobId ? upscaleJobs.get(dialogs.videoUpscale.jobId) ?? null : null)
const active = computed(() => Boolean(job.value && isUpscaleJobActive(job.value)))
const cancelling = computed(() => Boolean(job.value && cancellingUpscaleJobs.has(job.value.id)))
const current = computed(() => job.value ? upscaleCurrentEntry(job.value) : undefined)

const modeOptions = computed(() => [
  {value: 'fast' as const, icon: 'mdi-lightning-bolt-outline', title: t('video_upscale.mode_fast'), hint: t('video_upscale.mode_fast_hint'), model: catalogModelLine(UPSCALE_DEFAULT_MODELS.fast)},
  {value: 'quality' as const, icon: 'mdi-diamond-stone', title: t('video_upscale.mode_quality'), hint: t('video_upscale.mode_quality_hint'), model: catalogModelLine(UPSCALE_DEFAULT_MODELS.quality)},
  {value: 'other' as const, icon: 'mdi-view-grid-plus-outline', title: t('video_upscale.mode_other'), hint: otherModeHint.value, model: mode.value === 'catalog' ? catalogModelLine(catalogModel.value) : null},
])
/** Model name with its download state, so a card shows what the first run will fetch. */
function catalogModelLine(key: string) {
  const model = UPSCALE_MODEL_CATALOG.find((entry) => entry.key === key)
  if (!model || !customUpscaleModelsLoaded.value) return null
  const installed = Boolean(upscaleCatalogStatus.value[key]?.installed)
  const size = formatModelSizeMb(model.binBytes)
  return {installed, name: model.name, size: t('video_upscale.model_size', {size})}
}
const otherModeHint = computed(() => {
  if (mode.value === 'custom') return customModel.value
  return t('video_upscale.mode_other_hint')
})
const codecItems = computed(() => [
  {value: 'h264' as VideoUpscaleCodec, title: t('video_conversion.codec_h264'), tooltip: t('video_upscale.codec_h264_hint')},
  {value: 'hevc' as VideoUpscaleCodec, title: t('video_conversion.codec_hevc'), tooltip: t('video_upscale.codec_hevc_hint')},
])
const scaleItems = computed(() => VIDEO_UPSCALE_SCALES.map((value) => ({
  value,
  title: `${value}×`,
  disabled: scaleTooLarge(value),
  tooltip: outputSize(value) ? t('video_upscale.scale_result', {size: outputSize(value)}) : undefined,
})))
const previewItems = computed(() => VIDEO_UPSCALE_PREVIEW_SECONDS.map((value) => ({value, title: formatPreviewLength(value, t)})))

const dialogTitle = computed(() => job.value?.preview
  ? t('video_upscale.task_preview', {length: formatPreviewLength(job.value.preview, t)})
  : t('video_upscale.title'))
const dialogSubtitle = computed(() => {
  if (!job.value) return t('video_upscale.subtitle')
  return job.value.items.length > 1 ? t('video_upscale.selected_count', {count: job.value.items.length}) : fileName(formatDisplayPath(job.value.items[0]?.path))
})
const sourceTitle = computed(() => single.value
  ? fileName(formatDisplayPath(String(single.value.path)))
  : t('video_upscale.selected_count', {count: items.value.length}))

const inputSize = computed(() => {
  const width = Number(single.value?.width) || 0
  const height = Number(single.value?.height) || 0
  return width && height ? {width, height} : null
})
function outputSize(value: VideoUpscaleScale) {
  if (!inputSize.value) return ''
  const output = computeUpscaleOutputSize(inputSize.value.width, inputSize.value.height, value)
  return `${output.width} × ${output.height}`
}
function scaleTooLarge(value: VideoUpscaleScale) {
  return Boolean(inputSize.value && isUpscaleOutputTooLarge(computeUpscaleOutputSize(inputSize.value.width, inputSize.value.height, value)))
}

const statusProgress = computed(() => job.value ? upscaleJobProgress(job.value) : undefined)
const counts = computed(() => ({
  done: job.value?.items.filter((entry) => entry.status === 'done').length ?? 0,
  errors: job.value?.items.filter((entry) => entry.status === 'error').length ?? 0,
}))
const statusColor = computed(() => {
  if (!job.value) return 'primary'
  if (active.value) return current.value?.status === 'downloading' ? 'info' : 'primary'
  if (counts.value.errors) return 'error'
  return job.value.status === 'cancelled' ? 'warning' : 'success'
})
const statusIcon = computed(() => ({error: 'mdi-alert-circle-outline', warning: 'mdi-cancel', success: 'mdi-check-circle-outline'} as Record<string, string>)[statusColor.value] || 'mdi-check')
const statusTitle = computed(() => {
  if (!job.value) return ''
  if (cancelling.value && active.value) return t('video_upscale.cancelling')
  if (active.value) {
    if (current.value && isUpscaleEntryFinalizing(current.value)) return t('video_upscale.status_encoding')
    return t(`video_upscale.status_${current.value?.status || 'queued'}`)
  }
  if (job.value.status === 'cancelled') return t('video_upscale.status_cancelled')
  if (job.value.preview && counts.value.done) return t('video_upscale.preview_ready_title')
  if (counts.value.errors && !counts.value.done) return t('video_upscale.status_error')
  return t('video_upscale.status_done')
})
const fullEstimate = computed(() => {
  const entry = job.value?.items[0]
  if (!job.value?.preview || entry?.status !== 'done' || !entry.startedAt || !entry.finishedAt) return null
  const elapsed = entry.finishedAt - entry.startedAt
  const media = items.value.find((item) => Number(item.id) === entry.id)
  const fps = entry.framesDone && elapsed > 0 ? entry.framesDone / (elapsed / 1000) : 0
  return {
    fps: fps > 0 ? (fps >= 10 ? Math.round(fps) : Math.round(fps * 10) / 10) : 0,
    seconds: estimateFullUpscaleSeconds(elapsed, job.value.preview, Number(media?.duration) || 0),
  }
})
const statusLines = computed(() => {
  const entry = current.value
  if (!job.value || !entry) return []
  if (active.value) {
    if (entry.status === 'downloading') {
      return [engine.value?.installed ? t('video_upscale.model_downloading') : t('video_upscale.engine_missing', {size: engine.value?.downloadSizeMb ?? '…'})]
    }
    if (isUpscaleEntryFinalizing(entry)) return []
    const parts = []
    if (entry.framesTotal) parts.push(t('video_upscale.frames', {done: entry.framesDone || 0, total: entry.framesTotal}))
    if (entry.etaSeconds != null) parts.push(t('video_upscale.eta', {eta: formatUpscaleEta(entry.etaSeconds, t)}))
    return [parts.join(' · ')].filter(Boolean)
  }
  if (job.value.preview && fullEstimate.value) {
    const lines = [t('video_upscale.preview_ready')]
    const facts = []
    if (fullEstimate.value.fps) facts.push(t('video_upscale.speed', {fps: fullEstimate.value.fps}))
    if (fullEstimate.value.seconds) facts.push(t('video_upscale.full_estimate', {eta: formatUpscaleEta(fullEstimate.value.seconds, t)}))
    if (facts.length) lines.push(facts.join(' · '))
    return lines
  }
  return job.value.preview ? [] : [t('video_upscale.finished', counts.value)]
})

const headerButtons = computed((): DialogHeaderButton[] => {
  if (!job.value) {
    return [{icon: 'play', text: t('video_upscale.start'), color: 'primary', loading: starting.value === 'full', disabled: !!starting.value || !items.value.length || !modelReady.value, action: () => { void launch() }}]
  }
  if (active.value) {
    const downloading = current.value?.status === 'downloading'
    return [{
      icon: 'stop-circle-outline',
      text: t(downloading ? 'video_upscale.cancel_download' : 'video_upscale.cancel'),
      color: 'warning',
      kind: 'tonal',
      disabled: cancelling.value,
      action: cancel,
    }]
  }
  const buttons: DialogHeaderButton[] = []
  if (items.value.length) buttons.push({icon: 'tune-variant', text: t('video_upscale.back_to_settings'), kind: 'tonal', action: backToSettings})
  if (job.value.preview && counts.value.done && items.value.length) {
    buttons.push({icon: 'play', text: t('video_upscale.start_full'), color: 'primary', loading: starting.value === 'full', disabled: !!starting.value, action: () => { void launch() }})
  } else {
    buttons.push({icon: 'check', text: t('common.close'), color: 'primary', action: close})
  }
  return buttons
})

function accent(color: string) {
  return {'--upscale-accent': `var(--v-theme-${color})`}
}
function entryIcon(entry: Entry) {
  return ({
    queued: 'mdi-timer-sand', downloading: 'mdi-download-outline', running: 'mdi-auto-fix', encoding: 'mdi-movie-cog-outline',
    done: 'mdi-check-circle-outline', error: 'mdi-alert-circle-outline', cancelled: 'mdi-cancel',
  } as Record<Entry['status'], string>)[entry.status]
}
function entryColor(entry: Entry) {
  return ({done: 'success', error: 'error', cancelled: 'warning', downloading: 'info', running: 'primary', encoding: 'primary'} as Partial<Record<Entry['status'], string>>)[entry.status]
}
function entryResolution(entry: Entry) {
  return entry.inputWidth && entry.outputWidth ? `${entry.inputWidth} × ${entry.inputHeight} → ${entry.outputWidth} × ${entry.outputHeight}` : ''
}
function moveMode(event: KeyboardEvent) {
  const step = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 0
  if (!step) return
  event.preventDefault()
  const options = modeOptions.value
  const next = (options.findIndex((option) => option.value === modeCard.value) + step + options.length) % options.length
  selectModeCard(options[next].value)
  const buttons = (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLButtonElement>('button')
  buttons?.[next]?.focus()
}
function openFile(filePath: string, reveal = false) {
  void openPath(filePath, reveal).catch(() => {})
}
function openDestinationBrowser() {
  // Defer opening so the parent dialog does not treat the nested picker as an outside click.
  window.setTimeout(() => { showBrowseDialog.value = true }, 0)
}
function onDestinationSelected(paths: string[]) {
  if (paths[0]) destination.value = paths[0]
}
async function loadEngine() {
  try { engine.value = (await typedApi.getUpscaleEngineStatus()).data } catch { engine.value = null }
}

function formatTimestamp(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const secs = total % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(secs)}` : `${pad(minutes)}:${pad(secs)}`
}

function formatElapsed(ms: number): string {
  if (ms < 1000) return `${Math.max(1, Math.round(ms))} ms`
  return `${(ms / 1000).toFixed(1)} s`
}

function clearTestFrame() {
  testFrameAbort?.abort()
  testFrameAbort = null
  loadingTestFrame.value = false
  testFrame.value = null
  testFramePositionIndex.value = 0
}

async function generateTestFrame(positionIndex = testFramePositionIndex.value) {
  const first = items.value[0]
  if (!first || starting.value) return
  testFrameAbort?.abort()
  const controller = new AbortController()
  testFrameAbort = controller
  loadingTestFrame.value = true
  testFramePositionIndex.value = positionIndex
  try {
    const position = TEST_FRAME_POSITIONS[positionIndex % TEST_FRAME_POSITIONS.length]
    const response = await typedApi.upscalePreviewFrame({
      item: {id: Number(first.id), path: String(first.path)},
      options: {...modelOptions.value, scale: scale.value, position},
    }, controller.signal)
    if (controller.signal.aborted) return
    testFrame.value = response.data
    if (engine.value && !engine.value.installed) void loadEngine()
    if (mode.value !== 'custom') void loadCustomUpscaleModels().catch(() => {})
  } catch (error) {
    if (controller.signal.aborted) return
    setNotification({type: 'error', title: t('video_upscale.test_frame'), text: error instanceof Error ? error.message : String(error)})
  } finally {
    if (testFrameAbort === controller) {
      testFrameAbort = null
      loadingTestFrame.value = false
    }
  }
}

function nextTestFrame() {
  const nextIndex = (testFramePositionIndex.value + 1) % TEST_FRAME_POSITIONS.length
  void generateTestFrame(nextIndex)
}

async function launch(preview?: VideoUpscalePreviewSeconds) {
  if (starting.value || !items.value.length) return
  starting.value = preview ? 'preview' : 'full'
  try {
    const source = preview ? items.value.slice(0, 1) : items.value
    const response = await typedApi.upscaleVideos({
      items: source.map((item) => ({id: Number(item.id), path: String(item.path)})),
      options: {
        ...modelOptions.value,
        scale: scale.value,
        codec: codec.value,
        destination: destination.value?.trim() || undefined,
        addToLibrary: addToLibrary.value,
        ...(preview ? {preview} : {}),
      },
    })
    trackUpscaleJob(response.data, items.value)
    dialogs.videoUpscale.jobId = response.data.id
  } catch (error) {
    setNotification({type: 'error', title: t('video_upscale.title'), text: error instanceof Error ? error.message : String(error)})
  } finally { starting.value = null }
}
function cancel() {
  if (!job.value) return
  void cancelUpscaleJob(job.value.id).catch((error) => {
    setNotification({type: 'error', title: t('video_upscale.title'), text: error instanceof Error ? error.message : String(error)})
  })
}
function backToSettings() {
  dialogs.videoUpscale.jobId = null
}
function close() {
  dialogs.closeVideoUpscale()
}

/** Reopened from a notification before this page knew the job (e.g. after a reload). */
async function ensureJobLoaded(jobId: string | null) {
  if (!jobId || upscaleJobs.has(jobId)) return
  try {
    const {data} = await typedApi.getUpscaleJob(jobId)
    if (data) trackUpscaleJob(data)
  } catch {
    if (dialogs.videoUpscale.jobId === jobId) dialogs.videoUpscale.jobId = null
  }
}
watch(() => dialogs.videoUpscale.jobId, (jobId) => { void ensureJobLoaded(jobId) }, {immediate: true})
watch([mode, catalogModel, customModel, scale, codec, destination, addToLibrary, previewSeconds], () => {
  saveVideoUpscalePrefs({
    mode: mode.value,
    catalogModel: catalogModel.value,
    customModel: customModel.value,
    scale: scale.value,
    codec: codec.value,
    destination: destination.value?.trim() || '',
    addToLibrary: addToLibrary.value,
    previewSeconds: previewSeconds.value,
  })
})
// A remembered factor can be too large for this video.
watch(inputSize, () => {
  if (!scaleTooLarge(scale.value)) return
  const fitting = [...VIDEO_UPSCALE_SCALES].reverse().find((value) => !scaleTooLarge(value))
  if (fitting) scale.value = fitting
}, {immediate: true})
// The first run installs the engine and the model; the settings then no longer offer their download.
watch(active, (now, before) => {
  if (!before || now) return
  void loadEngine()
  void loadCustomUpscaleModels().catch(() => {})
})
watch(() => [dialogs.videoUpscale.show, items.value[0]?.id], () => { clearTestFrame() })
// A remembered model may have been removed from the folder; fall back to the first usable one.
watch(validCustomModels, (models) => {
  if (!customUpscaleModelsLoaded.value || models.some((model) => model.id === customModel.value)) return
  customModel.value = models[0]?.id || ''
})
onBeforeUnmount(() => { clearTestFrame() })
onMounted(() => {
  void loadEngine()
  void loadCustomUpscaleModels().catch(() => {})
})
</script>

<style scoped>
.upscale-hero {
  --upscale-accent: var(--v-theme-primary);
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.upscale-hero__icon {
  display: grid;
  flex-shrink: 0;
  place-items: center;
  width: 40px;
  height: 40px;
  border-radius: 12px;
  background: rgba(var(--v-theme-primary), .1);
  color: rgb(var(--v-theme-primary));
}

.upscale-hero__text {
  flex: 1;
  min-width: 0;
}

.upscale-hero__title {
  font-size: .9375rem;
  font-weight: 600;
  line-height: 1.3;
}

.upscale-hero__line {
  margin-top: 2px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .8125rem;
  line-height: 1.4;
}

.upscale-hero__resolution {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 2px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .8125rem;
  font-variant-numeric: tabular-nums;
}

.upscale-hero__resolution strong {
  color: rgb(var(--v-theme-primary));
  font-weight: 600;
}

.upscale-hero__percent {
  font-size: .8125rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.upscale-settings {
  display: grid;
  gap: 12px;
}

.upscale-heading {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
  font-size: .875rem;
  font-weight: 600;
}

.upscale-label {
  margin: 12px 0 6px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  font-weight: 500;
}

.upscale-heading + .upscale-label {
  margin-top: 0;
}

.upscale-label--inline {
  margin: 0;
}

.upscale-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.upscale-segmented {
  display: flex;
}

/* The mode choice is a large segmented control: the same frame and selected state, with a description per option. */
.upscale-modes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, max(210px, 45%)), 1fr));
  gap: 4px;
  padding: 4px;
  border: 1px solid rgba(var(--v-theme-on-surface), .07);
  border-radius: 14px;
  background: rgba(var(--v-theme-on-surface), .035);
}

.upscale-mode:last-child {
  grid-column: 1 / -1;
}

.upscale-mode {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-content: space-between;
  align-items: start;
  min-width: 0;
  overflow-wrap: anywhere;
  gap: 10px;
  padding: 10px 12px;
  border: 1px solid transparent;
  border-radius: 10px;
  color: rgba(var(--v-theme-on-surface), .75);
  text-align: start;
  cursor: pointer;
  transition: background-color .15s, color .15s, box-shadow .15s;
}

.upscale-mode:hover {
  background: rgba(var(--v-theme-primary), .05);
}

.upscale-mode.is-selected {
  border-color: rgba(var(--v-theme-primary), .18);
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  box-shadow: 0 1px 4px rgb(0 0 0 / 7%);
}

.upscale-mode:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.upscale-mode__icon {
  display: grid;
  flex-shrink: 0;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: 9px;
  background: rgba(var(--v-theme-on-surface), .06);
  transition: background-color .15s, color .15s;
}

.upscale-mode.is-selected .upscale-mode__icon {
  background: rgba(var(--v-theme-primary), .12);
  color: rgb(var(--v-theme-primary));
}

.upscale-mode__text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.upscale-mode__title {
  font-size: .875rem;
  font-weight: 600;
}

.upscale-mode.is-selected .upscale-mode__title {
  color: rgb(var(--v-theme-primary));
}

.upscale-mode__hint {
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .75rem;
  line-height: 1.4;
}

.upscale-mode__model {
  grid-column: 1 / -1;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 4px 8px;
  padding-top: 8px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), .1);
  font-size: .6875rem;
  line-height: 1.4;
}

.upscale-mode__name {
  font-size: .75rem;
  font-weight: 600;
}

.upscale-mode__size {
  padding: 2px 6px;
  border-radius: 6px;
  background: rgba(var(--v-theme-on-surface), .06);
  white-space: nowrap;
}

.upscale-mode__status {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  gap: 5px;
  color: rgba(var(--v-theme-on-surface), .65);
}

.upscale-mode__status.is-installed .v-icon {
  color: rgb(var(--v-theme-success));
}

.upscale-other {
  margin-top: 10px;
}

.upscale-other .upscale-hint {
  margin-bottom: 8px;
}

.upscale-custom-list {
  display: grid;
  gap: 6px;
}

.upscale-custom-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  border-radius: 12px;
  text-align: start;
  cursor: pointer;
  transition: border-color .15s, background-color .15s;
}

.upscale-custom-item:hover {
  background: rgba(var(--v-theme-primary), .04);
}

.upscale-custom-item.is-selected {
  border-color: rgba(var(--v-theme-primary), .45);
  background: rgba(var(--v-theme-primary), .06);
}

.upscale-custom-item.is-selected .v-icon {
  color: rgb(var(--v-theme-primary));
}

.upscale-custom-item:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.upscale-custom-item__name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  font-size: .875rem;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.upscale-custom-item__meta {
  flex-shrink: 0;
  color: rgba(var(--v-theme-on-surface), .55);
  font-size: .75rem;
}

.upscale-switch {
  margin-top: 6px;
}

.upscale-switch :deep(.v-label) {
  opacity: 1;
  font-size: .875rem;
}

.upscale-hint {
  margin: 0 0 4px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  line-height: 1.45;
}

.upscale-trial {
  border-style: dashed;
  border-color: rgba(var(--v-theme-secondary), .4);
  background: rgba(var(--v-theme-secondary), .04);
}

.upscale-trial__controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 8px;
}

.upscale-trial__buttons {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.upscale-compare {
  display: grid;
  gap: 6px;
  margin-top: 12px;
}

.upscale-compare__bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.upscale-compare__meta {
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  font-variant-numeric: tabular-nums;
}

.upscale-compare__actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.upscale-notes {
  display: grid;
  gap: 6px;
  padding: 0 4px;
}

.upscale-note {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  line-height: 1.45;
}

.upscale-note--warning {
  color: rgb(var(--v-theme-warning));
}

.upscale-note .v-icon {
  flex-shrink: 0;
  margin-top: 1px;
}

.upscale-items {
  display: grid;
  gap: 8px;
}

.upscale-item {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .08);
  border-radius: 14px;
  background: rgba(var(--v-theme-surface), .55);
}

.upscale-item--running,
.upscale-item--encoding,
.upscale-item--downloading {
  border-color: rgba(var(--v-theme-primary), .25);
}

.upscale-item__icon {
  --upscale-accent: var(--v-theme-on-surface);
  display: grid;
  flex-shrink: 0;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: rgba(var(--upscale-accent), .1);
  color: rgb(var(--upscale-accent));
}

.upscale-item__body {
  flex: 1;
  min-width: 0;
}

.upscale-item__name {
  overflow: hidden;
  font-size: .875rem;
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.upscale-item__meta {
  overflow: hidden;
  color: rgba(var(--v-theme-on-surface), .6);
  font-size: .75rem;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.upscale-item__message {
  margin-top: 4px;
  font-size: .75rem;
  white-space: pre-line;
  overflow-wrap: anywhere;
}

.upscale-item__actions {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  gap: 2px;
}

@media (max-width: 600px) {
  .upscale-item {
    flex-wrap: wrap;
  }

  .upscale-item__actions {
    width: 100%;
    justify-content: flex-end;
  }
}

@media (prefers-reduced-motion: reduce) {
  .upscale-mode,
  .upscale-mode__icon {
    transition: none;
  }
}
</style>
