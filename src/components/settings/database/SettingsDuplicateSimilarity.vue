<template>
  <div class="similarity-settings">
    <Teleport to="#duplicates-search-option" defer>
      <v-switch v-if="similarityMode" v-model="draft.searchSimilarVideos" color="primary" inset hide-details
        class="mt-0 settings-switch settings-switch--with-description similarity-feature"
        data-testid="similarity-search-videos">
        <template #label>
          <div class="d-flex flex-column ml-4">
            <div class="text-body-1 text-high-emphasis">{{ t('duplicateSimilarity.searchSimilarVideos') }}</div>
            <i18n-t keypath="duplicateSimilarity.searchSimilarVideosHint" tag="div" scope="global" class="text-caption text-medium-emphasis mt-1">
              <template #visualIndex>
                <button type="button" class="similarity-ref" @click.stop="revealTarget('index')">
                  <v-icon size="12">mdi-image-search-outline</v-icon>{{ t('duplicateSimilarity.visualIndexLink') }}</button>
              </template>
            </i18n-t>
          </div>
        </template>
      </v-switch>
    </Teleport>
    <SettingsGroupLabel id="similarity-criteria-label" :title="t('duplicateSimilarity.levelsTitle')" icon="layers-outline" accent class="similarity-group" />
    <SettingsSection id="settings-duplicate-options" class="settings-compact-group" padded>
      <div class="similarity-card">
        <div v-if="error" class="similarity-toolbar">
          <div class="similarity-status similarity-status--error" role="status" aria-live="polite">
            <v-icon size="15">mdi-alert-circle-outline</v-icon>{{ error }}
            <v-btn size="x-small" variant="tonal" color="primary" rounded="lg" prepend-icon="mdi-refresh" class="similarity-status__retry" @click="save">{{ t('duplicateSimilarity.retry') }}</v-btn>
          </div>
        </div>
        <section class="similarity-levels" aria-labelledby="similarity-criteria-label">
          <ul class="level-list">
            <SettingsResponsiveRow v-for="level in levels" :key="level.key" as="li" class="level-row"
              :class="[`level-row--${level.key}`, {'level-row--off': level.off}]"
              :title="t(`duplicateSimilarity.level_${level.key}`)" :description="level.hint" :icon="level.icon" :off="level.off">
              <template #actions>
                <span class="level-row__action">{{ level.off ? t('duplicateSimilarity.level_versionOff') : t(`duplicateSimilarity.level_${level.key}Action`) }}</span>
              </template>
            </SettingsResponsiveRow>
          </ul>
          <p class="similarity-caption level-note">
            <v-icon size="15" aria-hidden="true">{{ levelIcons.none }}</v-icon><span>{{ t('duplicateSimilarity.level_noneHint') }}</span>
          </p>
          <SettingsResponsiveRow v-if="draft.searchSimilarVideos" class="similarity-strictness"
            title-id="similarity-strictness-label" title-tag="h4" icon="tune-variant"
            :title="t('duplicateSimilarity.strictness')" :description="t('duplicateSimilarity.strictnessHint')">
            <template #actions>
              <SettingsSegmentedControl v-model="draft.visualStrictness" compact class="similarity-strictness__toggle"
                :label="t('duplicateSimilarity.strictness')" :items="strictnessItems" />
            </template>
          </SettingsResponsiveRow>
        </section>
      </div>
    </SettingsSection>

    <SettingsGroupLabel id="similarity-merge-label" :title="t('duplicateSimilarity.afterMerge')" icon="call-merge" accent class="similarity-group" />
    <SettingsSection id="settings-duplicate-merge" class="settings-compact-group" padded>
      <div class="similarity-card">
        <section class="similarity-panel" aria-labelledby="similarity-merge-label">
          <div class="similarity-outcome">
            <div class="similarity-fields">
              <v-select v-model="draft.priority" :items="priorities" :label="t('duplicateSimilarity.original')"
                :prepend-inner-icon="priorityIcons[draft.priority]"
                class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
                density="compact" variant="outlined" rounded="lg" hide-details />
              <v-select v-model="draft.files" :items="fileActions" :label="t('duplicateSimilarity.otherFiles')"
                :prepend-inner-icon="fileActionIcons[draft.files]"
                class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
                density="compact" variant="outlined" rounded="lg" hide-details />
            </div>
            <p class="similarity-caption mt-2">{{ t('duplicateSimilarity.overrideShort') }}</p>
            <div v-if="draft.files === 'delete'" class="similarity-note mt-2">
              <v-icon size="17">mdi-shield-check-outline</v-icon><span>{{ t('duplicateSimilarity.deleteVerified') }}</span>
            </div>
          </div>

          <SettingsResponsiveRow class="similarity-auto" title-tag="h4" icon="set-merge"
            :title="t('duplicateSimilarity.autoMerge')" :description="t('duplicateSimilarity.autoExactHint')">
            <template #actions>
              <v-switch :model-value="draft.autoMerge" :disabled="draft.files !== 'keep'" color="primary" inset hide-details
                @update:model-value="setAutoMerge"
                :aria-label="t('duplicateSimilarity.autoMerge')" />
            </template>
          </SettingsResponsiveRow>
        </section>
      </div>
    </SettingsSection>
  </div>
</template>
<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue'
import {useRouter} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {useSettingsStore} from '@/stores/settings'
import {setOption} from '@/services/settingsService'
import {useProFeatureGate} from '@/composable/useProFeatureGate'
import SettingsGroupLabel from '@/components/settings/SettingsGroupLabel.vue'
import SettingsResponsiveRow from '@/components/settings/SettingsResponsiveRow.vue'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsSegmentedControl from '@/components/ui/SettingsSegmentedControl.vue'
import {settingsSectionQuery} from '@/utils/settingsNavigation'
import {compactListProps, compactMenuProps} from '@/utils/compactFrostedSelect'
import '@/assets/styles/compact-frosted-select.css'
import {VISUAL_STRICTNESS, parseDuplicatePolicy, type SimilarityLevel, type VisualStrictness} from '@shared/duplicateSimilarity'
withDefaults(defineProps<{similarityMode?: boolean}>(), {similarityMode: true})
const {t, locale} = useI18n()
const router = useRouter()
const settings = useSettingsStore()
const draft = ref(parseDuplicatePolicy(settings.duplicateSimilarityPolicy))
function revealTarget(_name: 'index') {
  void router.push({path: '/settings', query: settingsSectionQuery('visual_hash_backfill')})
}
const strictnessValues = Object.keys(VISUAL_STRICTNESS) as VisualStrictness[]
const strictnessLabels: Record<VisualStrictness, string> = {
  loose: 'duplicateSimilarity.moreMatches', balanced: 'duplicateSimilarity.balanced', strict: 'duplicateSimilarity.stricter',
}
const strictnessItems = computed(() => strictnessValues.map(value => ({value, title: t(strictnessLabels[value])})))
const levelIcons: Record<SimilarityLevel, string> = {
  exact: 'mdi-check-decagram-outline', pending: 'mdi-timer-sand', version: 'mdi-image-multiple-outline', none: 'mdi-close-circle-outline',
}
const bytesFormatter = computed(() => new Intl.NumberFormat(locale.value, {maximumFractionDigits: 1}))
const candidateSize = computed(() => {
  const bytes = draft.value.sizeCandidateMinBytes
  return bytes >= 1024 ** 3 ? `${bytesFormatter.value.format(bytes / 1024 ** 3)} GB` : `${bytesFormatter.value.format(bytes / 1024 ** 2)} MB`
})
const levelHint = (level: SimilarityLevel) => t(`duplicateSimilarity.level_${level}Hint`, {size: candidateSize.value})
const levels = computed(() => (['exact', 'pending', 'version'] as const)
  .filter(key => key !== 'pending' || draft.value.sizeCandidateMinBytes > 0)
  .map(key => ({key, icon: levelIcons[key], hint: levelHint(key), off: key === 'version' && !draft.value.searchSimilarVideos})))
const saving = ref(false)
const error = ref('')
const stored = ref(JSON.stringify(draft.value))
watch(() => settings.duplicateSimilarityPolicy, value => {
  if (!saving.value) { draft.value = parseDuplicatePolicy(value); stored.value = JSON.stringify(draft.value) }
})
const proGate = useProFeatureGate()
// Turning auto-merge on is a Pro feature; turning it off is always allowed.
function setAutoMerge(value: boolean | null) {
  if (value && !proGate.requirePro('duplicate_automerge')) return
  draft.value.autoMerge = Boolean(value)
}
watch(() => draft.value.files, value => { if (value !== 'keep') draft.value.autoMerge = false })
const priorityIcons = {
  quality: 'mdi-high-definition',
  largest: 'mdi-file-upload-outline',
  smallest: 'mdi-file-download-outline',
  oldest: 'mdi-history',
  newest: 'mdi-new-box',
}
const fileActionIcons = {
  keep: 'mdi-content-save-all',
  delete: 'mdi-delete-outline',
}
const priorities = computed(() => (['quality', 'largest', 'smallest', 'oldest', 'newest'] as const).map(value => ({
  value, title: t(`duplicateSimilarity.${value}`), props: {prependIcon: priorityIcons[value]},
})))
const fileActions = computed(() => (['keep', 'delete'] as const).map(value => ({
  value, title: t(`duplicateSimilarity.${value}`), props: {prependIcon: fileActionIcons[value]},
})))
const changed = computed(() => JSON.stringify(draft.value) !== stored.value)
async function save(): Promise<boolean> {
  clearTimeout(autosaveTimer)
  if (!changed.value) return true
  saving.value = true; error.value = ''
  const previous = settings.duplicateSimilarityPolicy
  try {
    const value = JSON.stringify(parseDuplicatePolicy(draft.value))
    await setOption(value, 'duplicateSimilarityPolicy')
    stored.value = value
    return true
  } catch {
    settings.duplicateSimilarityPolicy = previous
    error.value = t('duplicateSimilarity.saveFailed')
    return false
  } finally { saving.value = false }
}
let autosaveTimer: ReturnType<typeof setTimeout> | undefined
function scheduleAutosave(delay = 600) {
  clearTimeout(autosaveTimer)
  autosaveTimer = setTimeout(() => {
    if (saving.value) return scheduleAutosave(300)
    if (changed.value) void save()
  }, delay)
}
watch(draft, () => { if (changed.value) { error.value = ''; scheduleAutosave() } }, {deep: true})
onBeforeUnmount(() => {
  clearTimeout(autosaveTimer)
  if (changed.value && !saving.value) void save()
})
defineExpose({save})
</script>
<style scoped>
.similarity-settings { display: contents; }
.similarity-card { container-type: inline-size; min-width: 0; }
.similarity-group { margin-block: 0; }
.similarity-levels, .similarity-panel { background: transparent; }
.similarity-panel { padding: 0; }
.similarity-caption { font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .65); margin: 0; }

/* feature toggle — same look as SettingsSwitch; rendered in the "Search the library" panel via Teleport */
.similarity-feature.settings-switch--with-description { padding-block: 6px; }
.similarity-feature :deep(.v-label) { background-color: transparent !important; opacity: 1; margin-left: 8px !important; }
.similarity-ref { display: inline-flex; align-items: center; gap: 3px; padding: 0 6px; margin-inline: 1px; border-radius: 5px; font: inherit; font-weight: 500; line-height: 1.45; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); border: 1px solid rgba(var(--v-theme-primary), .16); vertical-align: baseline; cursor: pointer; transition: background-color .15s ease, border-color .15s ease; }
.similarity-ref:hover { background: rgba(var(--v-theme-primary), .15); border-color: rgba(var(--v-theme-primary), .32); }
.similarity-ref:focus-visible { outline: 2px solid rgb(var(--v-theme-primary)); outline-offset: 1px; }

/* merge outcome */
.similarity-note { padding: 10px 12px; border-radius: 12px; background: rgba(var(--v-theme-primary), .05); display: flex; align-items: flex-start; gap: 8px; font-size: .75rem; line-height: 1.6; color: rgba(var(--v-theme-on-surface), .68); }
.similarity-note .v-icon { flex-shrink: 0; margin-top: 2px; color: rgb(var(--v-theme-primary)); }
.similarity-fields { display: flex; flex-wrap: wrap; gap: 12px 20px; }
.similarity-fields > .v-input { flex: 1 1 260px; min-width: 0; max-width: 100%; }
.similarity-settings :deep(.v-field__input) { font-size: .8125rem; line-height: 1.5; font-variant-numeric: tabular-nums; }
.similarity-settings :deep(.v-field-label) { font-size: .75rem; }
.similarity-settings :deep(.v-label.v-field-label--floating) { font-size: .6875rem; }
.similarity-auto { margin-top: 12px; padding-bottom: 0; border-top: 1px solid rgba(var(--v-theme-on-surface), .08); }
.similarity-toolbar { display: flex; align-items: center; justify-content: flex-end; gap: 8px 12px; flex-wrap: wrap; margin-bottom: 12px; }
.similarity-status { display: flex; align-items: center; justify-content: flex-end; gap: 6px; min-height: 20px; margin-left: auto; font-size: .75rem; color: rgba(var(--v-theme-on-surface), .5); }
.similarity-status .v-icon { color: rgb(var(--v-theme-success)); }
.similarity-status--saving { color: rgb(var(--v-theme-primary)); }
.similarity-status--error, .similarity-status--error .v-icon { color: rgb(var(--v-theme-error)); }
.similarity-status__retry { margin-left: 4px; letter-spacing: normal; text-transform: none; }
/* evidence levels */
.similarity-levels { --level-pad: 12px 0; --level-divider: 1px solid rgba(var(--v-theme-on-surface), .08); }
.level-list { margin: 0; padding: 0; list-style: none; }
.level-row { --tone: var(--v-theme-primary); }
.level-row:first-child { padding-top: 0; }
.similarity-levels > :last-child { padding-bottom: 0; }
.level-row + .level-row, .level-note, .similarity-strictness { border-top: var(--level-divider); }
.level-row--exact { --tone: var(--v-theme-success); }
.level-row--pending { --tone: var(--v-theme-warning); }
/* same columns as a level row: the icon sits in the 36px column, the text lines up with level descriptions */
.level-note { display: grid; grid-template-columns: 36px minmax(0, 1fr); align-items: center; gap: 0 12px; padding: var(--level-pad); overflow-wrap: anywhere; }
.level-note .v-icon { justify-self: center; color: rgba(var(--v-theme-on-surface), .45); }
.level-row__action { max-width: 100%; padding: 2px 8px; border-radius: 6px; font-size: .6875rem; font-weight: 600; white-space: normal; overflow-wrap: anywhere; color: rgb(var(--tone)); background: rgba(var(--tone), .1); }
.level-row--off .level-row__action { color: rgba(var(--v-theme-on-surface), .55); background: rgba(var(--v-theme-on-surface), .06); }
.similarity-strictness__toggle { max-width: 100%; box-sizing: border-box; }
@media (prefers-reduced-motion: reduce) {
  .similarity-settings *, .similarity-settings *::before { transition: none !important; animation: none !important; }
}
</style>
