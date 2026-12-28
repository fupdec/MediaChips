<template>
  <div class="filter-goal">
    <div class="filter-goal__bar">
      <v-text-field
        ref="goalField"
        v-model="goal"
        class="filter-goal__input"
        density="compact"
        variant="outlined"
        rounded="pill"
        hide-details
        clearable
        :placeholder="t('filter_goal.placeholder')"
        @keydown.enter.prevent="run($event.metaKey || $event.ctrlKey)"
      />
      <v-btn class="filter-goal__run" size="small" color="primary" variant="flat" rounded :disabled="!goalText" @click="run()">
        {{ t('filter_goal.run') }}
      </v-btn>
    </div>

    <div v-if="!suggestion || canUndo" class="filter-goal__examples">
      <template v-if="!suggestion">
        <button v-for="example in examples" :key="example" type="button" class="filter-goal__example" :title="t('filter_goal.ex_hint')" @click="runExample(example)">
          {{ example }}
        </button>
      </template>
      <button v-if="canUndo" type="button" class="filter-goal__example filter-goal__example--undo" @click="emit('undo')">
        {{ t('filter_goal.undo') }}
      </button>
    </div>

    <v-alert v-if="notRecognized" type="warning" variant="tonal" density="compact" rounded="lg" class="mt-2 text-caption">
      {{ t('filter_goal.bad_filters') }}
    </v-alert>

    <v-card v-if="suggestion" variant="outlined" rounded="lg" class="pa-3 mb-2 filter-goal__card">
      <div class="text-caption text-medium-emphasis mb-2">{{ t('filter_goal.preview') }}</div>
      <div class="filter-goal__filters">
        <code v-for="(item, index) in suggestedFilters" :key="index">{{ formatFilterPreview(item) }}</code>
      </div>
      <div v-if="suggestion.partial && suggestion.residual" class="text-caption text-warning mt-2">
        {{ t('filter_goal.partial_hint') }} <span class="selectable">«{{ suggestion.residual }}»</span>
      </div>
      <div class="d-flex flex-wrap ga-2 mt-3">
        <v-btn size="small" color="primary" rounded variant="flat" @click="apply(true)">{{ t('filter_goal.apply_run') }}</v-btn>
        <v-btn size="small" color="primary" rounded variant="tonal" @click="apply(false)">{{ t('filter_goal.apply') }}</v-btn>
        <v-btn size="small" rounded variant="text" @click="discard">{{ t('filter_goal.discard') }}</v-btn>
      </div>
    </v-card>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {buildLocalFilterAssistSuggestion} from '@shared/filterGoal'
import {isFilterGoalExample} from '@shared/filterGoalExamples'

/** Turns a short request ("favorite, rating > 4") into filter rows. Rules only: works at once and offline. */
const props = withDefaults(defineProps<{
  context: Record<string, unknown>
  /** The filters panel is shown. */
  active?: boolean
  /** Parent can restore filters from before the last apply. */
  canUndo?: boolean
}>(), {active: true, canUndo: false})
const emit = defineEmits<{apply: [value: Record<string, unknown>]; undo: []}>()

const PREVIEW_DELAY_MS = 180
// The key is older than this panel; renaming it would lose the user's recent requests.
const RECENT_GOALS_KEY = 'mediachips.localAi.filterGoals'
const RECENT_GOALS_LIMIT = 5

const {t} = useI18n()
const goalField = ref<{focus?: () => void} | null>(null)
const goal = ref<string | null>('')
const goalText = computed(() => String(goal.value || '').trim())
const suggestion = ref<Record<string, unknown> | null>(null)
const notRecognized = ref(false)

type Row = Record<string, unknown>
const availableFields = computed(() => (Array.isArray(props.context.availableFields) ? props.context.availableFields : []) as Row[])
const suggestedFilters = computed(() => (Array.isArray(suggestion.value?.filters) ? suggestion.value.filters : []) as Row[])

function loadRecentGoals(): string[] {
  try {
    const parsed = JSON.parse(localStorage.getItem(RECENT_GOALS_KEY) || '[]')
    if (!Array.isArray(parsed)) return []
    // Example texts depend on the UI language, so they are never "recent".
    return parsed.map((item) => String(item || '').trim()).filter((item) => item && !isFilterGoalExample(item)).slice(0, RECENT_GOALS_LIMIT)
  } catch {
    return []
  }
}
const recentGoals = ref(loadRecentGoals())

function rememberGoal(text: string) {
  if (!text || isFilterGoalExample(text)) return
  recentGoals.value = [text, ...recentGoals.value.filter((item) => item !== text)].slice(0, RECENT_GOALS_LIMIT)
  try {
    localStorage.setItem(RECENT_GOALS_KEY, JSON.stringify(recentGoals.value))
  } catch {
    // ignore quota / private mode
  }
}

const examples = computed(() => {
  const has = (param: string) => availableFields.value.some((field) => String(field.param) === param)
  const tags = availableFields.value.find((field) => field.type === 'array' && /tags?/i.test(String(field.name || '')))
  return [...new Set([
    ...recentGoals.value,
    t('filter_goal.ex_unwatched'),
    t('filter_goal.ex_favorite'),
    ...(has('time') ? [t('filter_goal.ex_resume')] : []),
    ...(has('createdAt') ? [t('filter_goal.ex_added')] : []),
    ...(has('duration') ? [t('filter_goal.ex_duration')] : []),
    ...(has('height') ? [t('filter_goal.ex_hd')] : []),
    ...(has('views') ? [t('filter_goal.ex_views')] : []),
    ...(has('codec') ? [t('filter_goal.ex_codec')] : []),
    ...(tags?.name ? [t('filter_goal.ex_empty_meta', {field: String(tags.name)})] : []),
  ])].slice(0, 6)
})

function trimmed(value: number) {
  return Number.isInteger(value) ? String(value) : value.toFixed(1)
}

function formatValue(param: string, value: unknown): string {
  if (Array.isArray(value)) return `[${value.join(', ')}]`
  if (typeof value !== 'number') return String(value ?? '')
  if (param === 'filesize') {
    for (const [unit, size] of [['GB', 1024 ** 3], ['MB', 1024 ** 2], ['KB', 1024]] as const) if (value >= size) return `${trimmed(value / size)} ${unit}`
    return `${value} B`
  }
  if (param === 'duration') return value >= 3600 ? `${trimmed(value / 3600)} h` : value >= 60 ? `${trimmed(value / 60)} min` : `${value} s`
  if (param === 'bitrate') return value >= 1000 ? `${trimmed(value / 1000)} Mbps` : `${value} kbps`
  return String(value)
}

function formatFilterPreview(item: Row): string {
  const param = String(item.param ?? '')
  const label = String(availableFields.value.find((field) => String(field.param) === param)?.name || param)
  const cond = String(item.cond ?? '')
  if (item.type === 'boolean') return `${label} = ${t(cond === '!=' ? 'filters.conditions.no' : 'filters.conditions.yes')}`
  if (cond === 'is null') return `${label}: ${t('filters.conditions.empty')}`
  if (cond === 'not null') return `${label}: ${t('filters.conditions.not_empty')}`
  return `${label} ${cond} ${formatValue(param, item.val)}`.trim()
}

function recognize(allowPartial: boolean) {
  return goalText.value ? buildLocalFilterAssistSuggestion({...props.context, goal: goalText.value}, {allowPartial}) : null
}

let previewTimer: ReturnType<typeof setTimeout> | undefined
watch(goal, () => {
  clearTimeout(previewTimer)
  notRecognized.value = false
  previewTimer = setTimeout(() => { suggestion.value = recognize(true) }, PREVIEW_DELAY_MS)
})

/** A fully understood request is applied at once; a partial one is shown first unless `force`. */
function run(force = false) {
  clearTimeout(previewTimer)
  if (!goalText.value) return
  suggestion.value = recognize(true)
  notRecognized.value = !suggestedFilters.value.length
  if (notRecognized.value) suggestion.value = null
  else if (force || !suggestion.value?.partial) apply(true)
}

function runExample(example: string) {
  goal.value = example
  run()
}

function apply(andFilter: boolean) {
  if (!suggestedFilters.value.length) return
  rememberGoal(goalText.value)
  emit('apply', {...suggestion.value, ...(andFilter && {run: true, replace: true})})
  goal.value = ''
  discard()
}

function discard() {
  suggestion.value = null
  notRecognized.value = false
}

const focusGoal = () => void nextTick(() => goalField.value?.focus?.())
onMounted(() => { if (props.active) focusGoal() })
watch(() => props.active, (active) => { if (active) focusGoal() })
onBeforeUnmount(() => clearTimeout(previewTimer))
</script>

<style scoped>
.filter-goal {
  min-width: 0;
}
.filter-goal__bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px 8px;
}
.filter-goal__input {
  flex: 1 1 240px;
  min-width: 200px;
}
.filter-goal__input :deep(.v-field) {
  --v-input-control-height: 28px;
  border-radius: 8px !important;
}
.filter-goal__input :deep(.v-field__input) {
  min-height: 28px !important;
  max-height: 28px !important;
  padding-block: 0 !important;
  padding-inline: 12px 8px !important;
  font-size: 0.75rem !important;
}
.filter-goal__input :deep(.v-field__append-inner) {
  padding-top: 0 !important;
  align-self: center;
}
.filter-goal__run {
  border-radius: 8px !important;
  font-weight: 400;
  letter-spacing: normal;
  text-transform: none;
}
.filter-goal__examples {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}
.filter-goal__example {
  padding: 2px 10px;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 999px;
  background: rgb(var(--v-theme-surface));
  color: rgba(var(--v-theme-on-surface), 0.72);
  font-size: 0.7rem;
  line-height: 1.4;
  cursor: pointer;
}
.filter-goal__example:hover {
  border-color: rgba(var(--v-theme-primary), 0.35);
  color: rgb(var(--v-theme-primary));
}
.filter-goal__example--undo {
  border-color: rgba(var(--v-theme-warning), 0.35);
  color: rgb(var(--v-theme-warning));
}
.filter-goal__card {
  max-height: min(36vh, 320px);
  margin-top: 12px;
  overflow: auto;
  border-color: rgba(var(--v-theme-on-surface), 0.14) !important;
  background: rgb(var(--v-theme-surface)) !important;
}
.filter-goal__filters {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.filter-goal__filters code {
  padding: 4px 8px;
  border: 1px solid rgba(var(--v-theme-primary), 0.16);
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), 0.08);
  font-size: 0.72rem;
  word-break: break-word;
}
</style>
