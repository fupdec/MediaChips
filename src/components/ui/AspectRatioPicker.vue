<template>
  <div>
    <div class="aspect-ratio-cards">
      <button
        v-if="allowAuto"
        type="button"
        class="aspect-ratio-card"
        :class="{'aspect-ratio-card--active': selectedPresetId === 'auto'}"
        :aria-pressed="selectedPresetId === 'auto'"
        @click="selectPreset('auto')"
      >
        <span class="aspect-ratio-sample" :style="getSampleStyle(1)">
          <v-icon size="small">mdi-auto-fix</v-icon>
        </span>
        <span class="aspect-ratio-card__label">{{ t('media.type.image_aspect_auto') }}</span>
      </button>

      <button
        v-for="preset in aspectRatioPresets"
        :key="preset.id"
        type="button"
        class="aspect-ratio-card"
        :class="{'aspect-ratio-card--active': selectedPresetId === preset.id}"
        :aria-pressed="selectedPresetId === preset.id"
        @click="selectPreset(preset.id)"
      >
        <span class="aspect-ratio-sample" :style="getSampleStyle(preset.value)">
          <v-icon size="small">{{ preset.icon }}</v-icon>
        </span>
        <span class="aspect-ratio-card__label">{{ preset.label }}</span>
      </button>

      <button
        type="button"
        class="aspect-ratio-card"
        :class="{'aspect-ratio-card--active': selectedPresetId === 'custom'}"
        :aria-pressed="selectedPresetId === 'custom'"
        @click="selectPreset('custom')"
      >
        <span
          class="aspect-ratio-sample aspect-ratio-sample--custom"
          :style="customSampleStyle"
        >
          <v-icon size="small">mdi-pencil-outline</v-icon>
        </span>
        <span class="aspect-ratio-card__label">
          {{ t('meta.settings.image_aspect_ratio_custom') }}
        </span>
      </button>
    </div>

    <div v-if="selectedPresetId === 'custom'" class="aspect-ratio-custom mt-4">
      <div class="aspect-ratio-custom__inputs">
        <v-text-field
          v-model.number="customWidth"
          type="number"
          min="1"
          step="1"
          density="compact"
          variant="outlined"
          hide-details="auto"
          :label="t('meta.settings.image_aspect_ratio_width')"
          class="aspect-ratio-custom__field"
          @update:model-value="applyCustomRatio"
        />
        <span class="aspect-ratio-custom__sep text-medium-emphasis">:</span>
        <v-text-field
          v-model.number="customHeight"
          type="number"
          min="1"
          step="1"
          density="compact"
          variant="outlined"
          hide-details="auto"
          :label="t('meta.settings.image_aspect_ratio_height')"
          class="aspect-ratio-custom__field"
          @update:model-value="applyCustomRatio"
        />
        <span
          class="aspect-ratio-sample aspect-ratio-sample--live"
          :style="customSampleStyle"
        >
          <v-icon size="small">mdi-image-outline</v-icon>
        </span>
      </div>
      <div class="text-caption text-medium-emphasis mt-2">
        {{ t('meta.settings.image_aspect_ratio_custom_hint') }}
      </div>
      <div v-if="customRatioError" class="text-caption text-error mt-1">
        {{ customRatioError }}
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {approxAspectRatioParts} from '@/utils/aspectRatioParts'
import {aspectRatioPresets, type AspectRatioPreset} from '@/utils/tagAspectRatioPresets'

type PresetId = AspectRatioPreset['id'] | 'auto' | 'custom'

const ASPECT_RATIO_EPSILON = 0.001
const SAMPLE_MAX_SIZE = 36

/** Card picture ratio (width / height). With `allowAuto`, null means "no own ratio". */
const props = defineProps<{allowAuto?: boolean}>()
const ratio = defineModel<number | null>({default: null})

const {t} = useI18n()
const selectedPresetId = ref<PresetId>('1:1')
const customWidth = ref(3)
const customHeight = ref(4)
const lastCustomWidth = ref(3)
const lastCustomHeight = ref(4)
const customRatioError = ref('')
/** Ratio this picker set itself: typing 1:1 must not jump from "custom" to the preset. */
let ownRatio: number | null | undefined

function getSampleStyle(value: number) {
  const width = value >= 1 ? SAMPLE_MAX_SIZE : Math.max(12, Math.round(SAMPLE_MAX_SIZE * value))
  const height = value >= 1 ? Math.max(12, Math.round(SAMPLE_MAX_SIZE / value)) : SAMPLE_MAX_SIZE
  return {width: `${width}px`, height: `${height}px`}
}

/** Null while the typed numbers do not make a ratio. */
const typedRatio = computed(() => {
  const value = Number(customWidth.value) / Number(customHeight.value)
  return Number(customWidth.value) > 0 && Number.isFinite(value) && value > 0 ? value : null
})

const customSampleStyle = computed(() => getSampleStyle(typedRatio.value ?? (ratio.value || 1)))

function setRatio(value: number | null) {
  ownRatio = value
  ratio.value = value
}

function selectPreset(id: PresetId) {
  selectedPresetId.value = id
  customRatioError.value = ''
  if (id === 'custom') {
    customWidth.value = lastCustomWidth.value
    customHeight.value = lastCustomHeight.value
    applyCustomRatio()
    return
  }
  setRatio(aspectRatioPresets.find(preset => preset.id === id)?.value ?? null)
}

function applyCustomRatio() {
  if (selectedPresetId.value !== 'custom') return
  if (!typedRatio.value) {
    customRatioError.value = t('meta.settings.image_aspect_ratio_custom_invalid')
    return
  }
  customRatioError.value = ''
  lastCustomWidth.value = Number(customWidth.value)
  lastCustomHeight.value = Number(customHeight.value)
  setRatio(typedRatio.value)
}

watch(ratio, (value) => {
  if (value === ownRatio) return
  ownRatio = undefined
  customRatioError.value = ''
  if (!value && props.allowAuto) {
    selectedPresetId.value = 'auto'
    return
  }
  const current = value || 1
  const preset = aspectRatioPresets.find(item => Math.abs(item.value - current) < ASPECT_RATIO_EPSILON)
  if (preset) {
    selectedPresetId.value = preset.id
    return
  }
  selectedPresetId.value = 'custom'
  const parts = approxAspectRatioParts(current)
  customWidth.value = lastCustomWidth.value = parts.width
  customHeight.value = lastCustomHeight.value = parts.height
}, {immediate: true})
</script>

<style scoped>
.aspect-ratio-cards {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.aspect-ratio-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-width: 72px;
  padding: 10px 12px;
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  border-radius: 12px;
  background: transparent;
  color: inherit;
  cursor: pointer;
  transition: border-color 0.15s ease, background-color 0.15s ease;
}

.aspect-ratio-card:hover {
  border-color: rgb(var(--v-theme-primary));
}

.aspect-ratio-card--active {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.08);
}

.aspect-ratio-card__label {
  font-size: 0.8125rem;
  line-height: 1.2;
  white-space: nowrap;
}

.aspect-ratio-sample {
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  display: flex;
  justify-content: center;
  align-items: center;
  border-radius: 4px;
  background-color: rgba(121, 121, 121, 0.164);
  flex-shrink: 0;
}

.aspect-ratio-sample--custom {
  min-width: 20px;
  min-height: 20px;
}

.aspect-ratio-custom__inputs {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
}

.aspect-ratio-custom__field {
  max-width: 110px;
}

.aspect-ratio-custom__sep {
  font-size: 1.25rem;
  font-weight: 600;
  line-height: 1;
}

.aspect-ratio-sample--live {
  margin-left: 4px;
}
</style>
