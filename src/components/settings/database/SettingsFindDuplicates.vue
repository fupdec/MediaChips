<template>
  <section id="settings-find-duplicates" class="duplicates-section">
    <SettingsToolPanel
      class="duplicates-search"
      :title="t('duplicateSimilarity.searchTitle')"
      icon="magnify"
      :description="t('duplicateSimilarity.searchHint')"
    >
      <div class="duplicates-search__controls">
        <v-select v-model="mediaTypeId" :items="mediaTypeItems" item-title="title" item-value="value"
          :prepend-inner-icon="mediaTypeItems.find(item => item.value === mediaTypeId)?.props.prependIcon"
          :label="t('settings_labels.database.find_duplicates_media_type')"
          class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
          variant="outlined" density="compact" rounded="lg" hide-details />
        <v-select v-model="duplicatesBy" :items="modeItems" item-title="title" item-value="value"
          :prepend-inner-icon="modeItems.find(item => item.value === duplicatesBy)?.props.prependIcon"
          :label="t('settings_labels.database.find_duplicates_mode')"
          class="compact-frosted-select" :menu-props="compactMenuProps" :list-props="compactListProps"
          variant="outlined" density="compact" rounded="lg" hide-details />
        <div id="duplicates-search-option" class="duplicates-search__option" />
        <div class="duplicates-search__actions">
          <v-btn color="primary" rounded="lg" variant="flat" height="40" append-icon="mdi-arrow-right" :disabled="!mediaTypeId || !duplicatesBy" @click="openReview">
            {{ t('settings_labels.database.find_duplicates_open') }}
          </v-btn>
          <ButtonDocumentation id="settings.duplicates" dense/>
        </div>
      </div>
    </SettingsToolPanel>

    <section v-if="mergeProposals.length" class="duplicates-panel" data-testid="merge-proposals">
      <div class="duplicates-panel__heading">
        <span class="duplicates-panel__icon"><v-icon size="20">mdi-set-merge</v-icon></span>
        <div>
          <h3>{{ t('mergeProposal.title') }}</h3>
          <p>{{ t('mergeProposal.hint') }}</p>
        </div>
      </div>
      <div v-for="proposal in mergeProposals" :key="proposal.id" class="mb-4">
        <p class="text-caption">{{ t('mergeProposal.cards', {count: proposal.cards.length}) }}</p>
        <div v-for="card in proposal.cards" :key="card.id" class="text-caption">
          #{{ card.id }} · {{ card.name || formatDisplayPath(card.path) }} · {{ formatDisplayPath(card.path) }}
          <span v-if="card.copies.length"> · {{ t('mergeProposal.copies', {count: card.copies.length}) }}</span>
        </div>
        <div class="d-flex ga-2 mt-2">
          <v-btn size="small" color="primary" variant="flat" rounded="lg" @click="confirmProposal(proposal)">{{ t('mergeProposal.confirm') }}</v-btn>
          <v-btn size="small" variant="text" rounded="lg" @click="dismissProposal(proposal.id)">{{ t('mergeProposal.dismiss') }}</v-btn>
        </div>
      </div>
    </section>
  </section>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'
import SettingsToolPanel from '@/components/settings/SettingsToolPanel.vue'
import {computed, onMounted, ref, watch} from 'vue'
import {apiClient} from '@/services/apiClient'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {usePluginsStore} from '@/stores/plugins'
import {useDialogsStore} from '@/stores/dialogs'
import {
  getDefaultMediaTypeId,
  getCurrentMediaType,
  getMediaTypeKey,
} from '@/utils/mediaType'
import type {MediaType} from '@/types/media'
import {getDuplicateMenuModes, getDuplicatesGroupKey} from '@/utils/mediaSortFilter'
import {compactListProps, compactMenuProps} from '@/utils/compactFrostedSelect'
import '@/assets/styles/compact-frosted-select.css'

const props = defineProps<{saveSimilarity?: () => Promise<boolean>}>()
const {t} = useI18n()
const appStore = useAppStore()
const pluginsStore = usePluginsStore()
const dialogsStore = useDialogsStore()

const mediaTypeId = ref<number | null>(getDefaultMediaTypeId(appStore.mediaTypes))
const duplicatesBy = ref('similarity')
type MergeProposal = {id: string; suggestedSurvivorId: number; cards: Array<{id: number; name: string | null; path: string; copies: string[]}>}
const mergeProposals = ref<MergeProposal[]>([])
async function loadMergeProposals() {
  try { mergeProposals.value = (await apiClient.get<MergeProposal[]>('/api/media-merge-proposals')).data }
  catch { mergeProposals.value = [] }
}
async function confirmProposal(proposal: MergeProposal) {
  await apiClient.post(`/api/media-merge-proposals/${proposal.id}/confirm`, {survivorId: proposal.suggestedSurvivorId})
  await loadMergeProposals()
}
async function dismissProposal(id: string) {
  mergeProposals.value = (await apiClient.post<MergeProposal[]>(`/api/media-merge-proposals/${id}/dismiss`)).data
}
onMounted(loadMergeProposals)

const fallbackMediaTypeIcons: Record<string, string> = {
  video: 'video',
  image: 'image-outline',
  audio: 'music',
  text: 'file-document-outline',
  comic: 'book-open-page-variant-outline',
}
function mediaTypeIcon(item: MediaType): string {
  const key = getMediaTypeKey(item)
  const fallback = Object.hasOwn(fallbackMediaTypeIcons, key) ? fallbackMediaTypeIcons[key] : 'file-outline'
  const icon = String(item.icon || '').trim() || fallback
  return icon.startsWith('mdi-') ? icon : `mdi-${icon}`
}

const mediaTypeItems = computed(() =>
  (appStore.mediaTypes || []).map((item) => ({
    value: Number(item.id),
    title: item.name || `#${item.id}`,
    props: {prependIcon: mediaTypeIcon(item)},
  })),
)

const selectedMediaType = computed(() =>
  getCurrentMediaType(appStore.mediaTypes, mediaTypeId.value),
)

const modeItems = computed(() =>
  [{value: 'similarity', title: t('duplicateSimilarity.title'), props: {prependIcon: 'mdi-file-compare'}}, ...getDuplicateMenuModes(selectedMediaType.value, {scene: pluginsStore.isAdultEnabled}).map((mode) => ({
    value: mode.value,
    title: t(mode.labelKey),
    props: {prependIcon: mode.icon},
  }))],
)

watch(
  [selectedMediaType, modeItems],
  () => {
    const allowed = new Set(modeItems.value.map((item) => item.value))
    const preferred = getDuplicatesGroupKey(selectedMediaType.value, duplicatesBy.value)
    if (!allowed.has(duplicatesBy.value)) {
      duplicatesBy.value = allowed.has(preferred)
        ? preferred
        : (modeItems.value[0]?.value || 'filesize')
    }
  },
  {immediate: true},
)

async function openReview() {
  if (props.saveSimilarity && !await props.saveSimilarity()) return
  if (!mediaTypeId.value || !duplicatesBy.value) return
  dialogsStore.openDuplicateReview({
    mediaTypeId: Number(mediaTypeId.value),
    duplicatesBy: duplicatesBy.value,
  })
}
</script>

<style scoped>
.duplicates-section { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
.duplicates-panel { padding: var(--settings-card-padding, 20px); border: 1px solid rgba(var(--v-theme-on-surface), .09); border-radius: 18px; background: rgb(var(--v-theme-surface)); }
.duplicates-panel__heading { display: flex; align-items: flex-start; gap: 12px; margin-bottom: var(--settings-heading-gap, 12px); }
.duplicates-panel__icon { display: grid; place-items: center; width: 36px; height: 36px; flex-shrink: 0; border-radius: 11px; color: rgb(var(--v-theme-primary)); background: rgba(var(--v-theme-primary), .08); }
.duplicates-panel__heading :is(h3, h4) { font-size: .9375rem; font-weight: 600; line-height: 1.5; }
.duplicates-panel__heading p { margin: 3px 0 0; font-size: .8125rem; line-height: 1.5; color: rgba(var(--v-theme-on-surface), .6); }
.duplicates-search__controls { display: grid; grid-template-columns: 1fr 1.15fr; gap: 12px; align-items: center; }
.duplicates-search__option { grid-column: 1 / -1; }
.duplicates-search__option:empty { display: none; }
.duplicates-search__actions { grid-column: 1 / -1; display: flex; align-items: center; justify-content: flex-end; gap: 4px; }
@media (max-width: 600px) {
  .duplicates-search__controls { grid-template-columns: minmax(0, 1fr); }
  .duplicates-search__actions > .v-btn:not(.button-documentation--dense) { flex: 1; }
}
</style>
