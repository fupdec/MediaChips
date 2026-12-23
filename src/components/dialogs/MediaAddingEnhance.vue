<template>
  <v-card variant="tonal" color="primary" class="media-adding-enhance pa-4">
    <div class="text-subtitle-2">{{ t('media.adding.make_library_smart') }}</div>

    <template v-if="running">
      <v-progress-linear
        :model-value="progress"
        class="mt-3"
        color="primary"
        height="8"
        rounded
        :aria-label="t('media.adding.make_library_smart')"
      />
      <div class="media-adding-enhance__row mt-2">
        <div class="media-adding-enhance__text text-body-2" role="status">{{ status }}</div>
        <v-btn color="error" variant="text" rounded size="small" @click="emit('stop')">{{ t('common.stop') }}</v-btn>
      </div>
    </template>

    <template v-else>
      <div class="media-adding-enhance__text text-body-2 text-medium-emphasis mt-1">{{ plan }}</div>
      <div class="media-adding-enhance__row mt-3">
        <v-btn
          color="primary"
          variant="flat"
          rounded
          prepend-icon="mdi-auto-fix"
          :disabled="blocked || !selected.length"
          @click="emit('run')"
        >
          {{ t('media.adding.make_library_smart_start') }}
        </v-btn>
        <v-btn
          v-if="steps.length > 1"
          variant="text"
          rounded
          :append-icon="settingsOpen ? 'mdi-chevron-up' : 'mdi-chevron-down'"
          :aria-expanded="settingsOpen"
          @click="settingsOpen = !settingsOpen"
        >
          {{ t('media.adding.make_library_smart_configure') }}
        </v-btn>
      </div>

      <div v-if="settingsOpen && steps.length > 1" class="mt-3">
        <template v-for="step in steps" :key="step">
          <MediaAddingEnhanceOption
            v-model="selection[step]"
            :label="label(step)"
            :hint="hint(step)"
            :note="downloads[step] ? t('media.adding.make_library_smart_download', {size: downloads[step]}) : ''"
            :documentation="DOCUMENTATION[step]"
          />
          <MediaAddingEnhanceOption
            v-if="step === 'faces' && selection.faces"
            v-model="selection.blindFaceTags"
            class="media-adding-enhance__nested"
            :label="t('media.adding.make_library_smart_blind_faces')"
            :hint="t('media.adding.make_library_smart_blind_faces_hint')"
            :note="peopleCategory ? '' : t('media.adding.make_library_smart_blind_faces_need_category')"
            :disabled="!peopleCategory"
            documentation="media.adding.blind_faces"
          />
        </template>
      </div>

      <div v-if="summary.length" class="media-adding-enhance__summary text-body-2 mt-3">
        <div v-for="line in summary" :key="line">{{ line }}</div>
      </div>
      <slot />
    </template>
  </v-card>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import MediaAddingEnhanceOption from '@/components/dialogs/MediaAddingEnhanceOption.vue'
import {selectedEnhanceSteps, type EnhanceSelection, type EnhanceStep} from '@/utils/mediaAddingEnhance'

const props = defineProps<{
  /** Steps that make sense for the added files, in the order they run. */
  steps: EnhanceStep[]
  downloads: Partial<Record<EnhanceStep, number>>
  peopleCategory: boolean
  running: boolean
  /** Another heavy task occupies the same resources. */
  blocked: boolean
  progress: number
  status: string
  summary: string[]
}>()
const selection = defineModel<EnhanceSelection>('selection', {required: true})
const emit = defineEmits<{run: [], stop: []}>()

const DOCUMENTATION: Record<EnhanceStep, string> = {
  pathTags: 'media.parser',
  grids: 'settings.files.generated_previews',
  faces: 'media.face_recognition',
  clip: 'media.adding.visual_search',
  chapters: 'media.adding.chapters',
  neighborTags: 'media.adding.neighbor_tags',
  scrape: 'data_scraper',
  organize: 'media.adding.organize',
}
const KEYS: Record<EnhanceStep, string> = {
  pathTags: 'path_tags',
  grids: 'grids',
  faces: 'faces',
  clip: 'clip',
  chapters: 'chapters',
  neighborTags: 'neighbor_tags',
  scrape: 'scrape',
  organize: 'organize',
}

const {t} = useI18n()
const settingsOpen = ref(false)
const label = (step: EnhanceStep) => t(`media.adding.make_library_smart_${KEYS[step]}`)
const hint = (step: EnhanceStep) => t(`media.adding.make_library_smart_${KEYS[step]}_hint`)
const selected = computed(() => selectedEnhanceSteps(selection.value, props.steps))
const plan = computed(() => selected.value.map(label).join(' · ') || t('media.adding.make_library_smart_nothing'))
</script>

<style scoped>
.media-adding-enhance__row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.media-adding-enhance__row > .media-adding-enhance__text {
  flex: 1 1 12rem;
}

.media-adding-enhance__text {
  min-width: 0;
  overflow-wrap: anywhere;
}

.media-adding-enhance__nested {
  margin-left: 40px;
}

.media-adding-enhance__summary {
  font-variant-numeric: tabular-nums;
}
</style>
