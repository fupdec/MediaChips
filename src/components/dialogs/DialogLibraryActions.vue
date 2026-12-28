<template>
  <AppDialog
    :model-value="dialogsStore.libraryActions"
    :title="t('library_actions.title')"
    icon="lightning-bolt-outline"
    size="lg"
    :loading="checking || applying"
    @close="close"
  >
    <v-text-field
      v-model="recipeQuery"
      :placeholder="t('library_actions.ready_search')"
      prepend-inner-icon="mdi-lightning-bolt-outline"
      density="compact" variant="outlined" rounded="lg" hide-details clearable autofocus
    />
    <v-list v-if="recipes.length" density="compact" class="library-actions__recipes" rounded="lg">
      <v-list-item v-for="recipe in recipes" :key="recipe.key" :prepend-icon="recipe.action.icon" @click="useRecipe(recipe)">
        {{ recipe.condition.label }} → {{ recipe.action.label }}
      </v-list-item>
    </v-list>
    <div v-if="saved.length" class="d-flex flex-wrap ga-1 mt-2">
      <v-chip
        v-for="(item, index) in saved" :key="index" size="small" color="primary" variant="tonal" closable
        prepend-icon="mdi-bookmark-outline" @click="useSaved(item)" @click:close.stop="removeSaved(index)"
      >
        {{ item.name }}
      </v-chip>
    </div>

    <section class="library-actions__section">
      <h3>{{ t('library_actions.find_title') }}</h3>
      <div class="d-flex flex-wrap align-center ga-2">
        <v-chip-group v-model="mediaTypeId" mandatory selected-class="text-primary">
          <v-chip v-for="type in mediaTypes" :key="type.id" :value="type.id" size="small" :prepend-icon="`mdi-${type.icon || 'file'}`">{{ type.name }}</v-chip>
        </v-chip-group>
        <v-checkbox
          v-if="selection.length" v-model="onlySelected" density="compact" hide-details
          :label="t('library_actions.only_selected', {count: selection.length})"
        />
      </div>
      <v-text-field
        v-model="text" :placeholder="t('library_actions.text_placeholder')" prepend-inner-icon="mdi-magnify"
        density="compact" variant="outlined" rounded="lg" hide-details clearable
      />
      <FilterRow
        v-for="(filter, index) in filters" :key="filter.clientKey" :filter="filter" :index="index" :list-by="fields" editable
        @set-condition="filter.cond = $event"
        @set-value="filter.val = $event"
        @set-active="filter.active = $event"
        @remove="filters.splice(index, 1)"
        @duplicate="filters.splice(index + 1, 0, getFilterObject({...filter, clientKey: newKey()}))"
        @pick-date="pickDate(filter.val, (value) => { filter.val = value })"
      />
      <div class="d-flex flex-wrap align-center ga-2">
        <PresetMenu :label="t('library_actions.add_condition')" :items="conditions" @pick="addCondition"/>
        <v-btn-toggle v-if="filters.length > 1" v-model="filtersJoin" mandatory density="compact" variant="outlined" divided rounded="lg">
          <v-btn value="and" size="small">{{ t('filters.match_all') }}</v-btn>
          <v-btn value="or" size="small">{{ t('filters.match_any') }}</v-btn>
        </v-btn-toggle>
      </div>
      <FiltersAdd :params="fields" hide-floating-label @add="addFields"/>
    </section>

    <section class="library-actions__section">
      <h3>{{ t('library_actions.do_title') }}</h3>
      <LibraryActionStepRow
        v-for="(item, index) in steps" :key="item.key" v-model:draft="item.draft" :fields="editFields" :playlists="playlists"
        @remove="steps.splice(index, 1)"
        @pick-date="pickDate((item.draft as {value?: unknown}).value, (value) => { item.draft = {...item.draft, value} as StepDraft })"
      />
      <PresetMenu :label="t('library_actions.add_action')" :items="actions" @pick="addAction"/>
    </section>

    <section class="library-actions__section">
      <div v-if="error" class="text-error text-body-2">{{ error }}</div>
      <template v-else-if="preview">
        <div class="text-body-2">
          <b>{{ t('library_actions.found', {count: preview.matched}) }}</b>
          <template v-if="steps.length && !incomplete"> · {{ t('library_actions.will_change', {count: preview.total}) }}</template>
          <template v-if="preview.searchedFor"> · {{ t('library_actions.searched_for', {name: preview.searchedFor}) }}</template>
        </div>
        <div v-for="(count, reason) in preview.skipped" :key="reason" class="text-caption text-medium-emphasis">
          {{ t(`library_actions.skipped_${reason}`, {count}) }}
        </div>
        <ul class="library-actions__items">
          <li v-for="item in preview.items.slice(0, SHOWN)" :key="item.id">{{ item.name }}<template v-if="item.to"> → {{ item.to }}</template></li>
        </ul>
      </template>
      <div v-if="incomplete" class="text-caption text-warning">{{ t('library_actions.incomplete') }}</div>
      <div v-if="applyError" class="text-body-2 text-error">{{ applyError }}</div>
      <div v-if="message" class="text-caption text-success">{{ message }}</div>

      <div class="d-flex flex-wrap align-center ga-2 mt-2">
        <v-btn
          :color="isTrash ? 'error' : 'primary'" variant="flat" rounded
          :disabled="!canApply" :loading="applying" @click="apply"
        >
          {{ steps.length ? t('library_actions.apply', {count: preview?.total ?? 0}) : t('library_actions.show') }}
        </v-btn>
        <v-spacer/>
        <v-text-field
          v-model="saveName" :placeholder="t('library_actions.save_name')" density="compact" variant="outlined" hide-details
          class="library-actions__save" append-inner-icon="mdi-bookmark-plus-outline"
          @click:append-inner="saveAction" @keydown.enter.prevent="saveAction"
        />
      </div>
    </section>

    <v-dialog v-model="dateOpen" width="auto">
      <v-date-picker :model-value="dateValue" :title="t('filters.select_date')" color="primary" rounded="xl" @update:model-value="setDate"/>
    </v-dialog>
  </AppDialog>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, shallowRef, watch} from 'vue'
import dayjs from 'dayjs'
import {useI18n} from 'vue-i18n'
import FilterRow from '@/components/app/FilterRow.vue'
import FiltersAdd from '@/components/dialogs/filters/FiltersAdd.vue'
import LibraryActionStepRow from '@/components/dialogs/LibraryActionStepRow.vue'
import PresetMenu from '@/components/dialogs/LibraryActionPresetMenu.vue'
import AppDialog from '@/components/elements/AppDialog.vue'
import {reloadPlaylistsCatalog} from '@/composable/appCatalogs'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import type {BulkEditField, BulkEditFieldMeta} from '@/composable/useBulkMetaEdit'
import {useMetaAssignment} from '@/composable/useMetaAssignment'
import {runBulkDeleteJob} from '@/services/bulkDeleteJob'
import {getFilterObject, getListCond, getReadableDuration, getReadableFileSize} from '@/services/formatUtils'
import {trackOriginalJob} from '@/services/originalJobTracker'
import {addMediaToPlaylist, notifyPlaylistAdd} from '@/services/playlistAddMedia'
import {typedApi} from '@/services/typedApi'
import {libraryActionsApi} from '@/services/typedApi/libraryActions'
import {originalOperationsApi} from '@/services/typedApi/originalOperations'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import type {FilterListParam, FilterObject} from '@/types/common'
import type {Meta} from '@/types/stores'
import {getErrorResponseData} from '@/types/vue'
import {
  actionFields, actionPresets, conditionPresets, draftToStep, findRecipes, isExclusiveDraft, parseSavedActions, readyFilters,
  type ActionPreset, type ConditionPreset, type Recipe, type SavedLibraryAction, type StepDraft,
} from '@/utils/libraryActionPresets'
import {getDefaultMediaTypeId, getMenuOrderedMediaTypes} from '@/utils/mediaType'
import {useOpenMediaList} from '@/utils/openMediaList'
import {chunkIds} from '@/utils/trashBatches'
import type {LibraryActionPreview, LibraryActionResult, LibraryActionStep} from '@shared/libraryActions'
import {ORIGINAL_BATCH_MAX_ITEMS} from '@shared/originalOperations'

const SAVED_OPTION = 'libraryActions.saved'
const PREVIEW_DELAY_MS = 400
const SHOWN = 8

const {t} = useI18n()
const dialogsStore = useDialogsStore()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const pageCommands = useItemsPageCommands()
const {openMediaList} = useOpenMediaList()
const {fetchPinnedMetaForMediaType} = useMetaAssignment()

let keys = 0
const newKey = () => `action-${++keys}`

const mediaTypes = computed(() => getMenuOrderedMediaTypes(appStore.mediaTypes))
const onMediaPage = itemsStore.type === 'media'
const mediaTypeId = ref(Number((onMediaPage && itemsStore.environment?.media_type_id) || getDefaultMediaTypeId(appStore.mediaTypes)))
const mediaKind = computed(() => String(mediaTypes.value.find((type) => type.id === mediaTypeId.value)?.type || ''))
const selection = onMediaPage ? itemsStore.selection.map(Number) : []
const onlySelected = ref(selection.length > 0)

const metas = shallowRef<Meta[]>([])
const playlists = ref<Array<{id: number; name: string}>>([])
const text = ref<string | null>('')
const filters = ref<FilterObject[]>([])
const filtersJoin = ref<'and' | 'or'>('and')
const steps = ref<Array<{key: string; draft: StepDraft}>>([])
const recipeQuery = ref<string | null>('')
const saved = ref<SavedLibraryAction[]>([])
const saveName = ref('')

const preview = ref<LibraryActionPreview | null>(null)
const checking = ref(false)
const applying = ref(false)
const error = ref('')
const message = ref('')
const applyError = ref('')

const translate = (key: string, params?: Record<string, unknown>) => t(key, params ?? {})
const fields = computed((): FilterListParam[] => actionFields(mediaKind.value, metas.value, translate))
const editFields = computed((): BulkEditField[] => [
  {key: 'rating', kind: 'preset', type: 'preset-rating', name: t('meta.default_names.rating'), icon: 'star'},
  {key: 'favorite', kind: 'preset', type: 'preset-favorite', name: t('meta.default_names.favorite'), icon: 'heart'},
  {key: 'views', kind: 'preset', type: 'number', name: t('settings_labels.appearance.number_of_views'), icon: 'eye'},
  ...metas.value.map((meta) => ({key: meta.id, kind: 'meta', type: meta.type || 'array', name: meta.name || '', icon: meta.icon, meta: meta as BulkEditFieldMeta})),
])
const conditions = computed(() => conditionPresets(fields.value, translate, {size: (value) => getReadableFileSize(value), duration: getReadableDuration}))
const actions = computed(() => actionPresets(editFields.value, translate))
const recipes = computed(() => findRecipes(recipeQuery.value || '', conditions.value, actions.value))

const readySteps = computed(() => steps.value.map((item) => draftToStep(item.draft)))
const incomplete = computed(() => readySteps.value.some((step) => !step))
const isTrash = computed(() => steps.value.some((item) => item.draft.kind === 'trash'))
const request = computed(() => ({
  scope: {
    mediaTypeId: mediaTypeId.value,
    text: text.value?.trim() || undefined,
    filters: readyFilters(filters.value),
    filtersJoin: filtersJoin.value,
    ...(onlySelected.value && {ids: selection}),
  },
  steps: incomplete.value ? [] : readySteps.value as LibraryActionStep[],
}))
const canApply = computed(() => Boolean(preview.value?.id) && !checking.value && !applying.value && !incomplete.value && !error.value)

const errorText = (cause: unknown) => getErrorResponseData<{message?: string}>(cause)?.message
  || (cause instanceof Error ? cause.message : String(cause))

let timer: ReturnType<typeof setTimeout> | undefined
let controller: AbortController | null = null

/** What the button applies is always the preview on screen, so any change makes the old one unusable at once. */
function schedulePreview() {
  clearTimeout(timer)
  controller?.abort()
  // Otherwise the cancelled request would report that checking is over.
  controller = null
  checking.value = true
  timer = setTimeout(() => void loadPreview(), PREVIEW_DELAY_MS)
}

async function loadPreview() {
  const current = controller = new AbortController()
  checking.value = true
  error.value = ''
  try {
    const result = await libraryActionsApi.preview(request.value, current.signal)
    if (current === controller) preview.value = result
  } catch (cause) {
    if (current.signal.aborted || current !== controller) return
    preview.value = null
    error.value = errorText(cause)
  } finally {
    if (current === controller) checking.value = false
  }
}

watch(() => JSON.stringify(request.value), () => { message.value = ''; applyError.value = ''; schedulePreview() }, {immediate: true})

let metaRequest = 0
watch(mediaTypeId, async (id, previous) => {
  const own = ++metaRequest
  const rows = await fetchPinnedMetaForMediaType(id).catch(() => [])
  if (own !== metaRequest) return
  metas.value = rows.flatMap((row) => row.meta ? [row.meta] : [])
  if (previous === undefined) return
  // Another media type has other fields.
  const known = new Set([...fields.value.map((field) => String(field.param)), ...editFields.value.map((field) => String(field.key))])
  filters.value = filters.value.filter((filter) => known.has(String(filter.param)))
  steps.value = steps.value.filter(({draft}) => draft.kind !== 'edit' || known.has(String(draft.fieldKey)))
}, {immediate: true})

onMounted(async () => {
  const [lists, option] = await Promise.allSettled([typedApi.getPlaylists(), typedApi.getSetting(SAVED_OPTION)])
  if (lists.status === 'fulfilled') playlists.value = lists.value.data.map((item) => ({id: Number(item.id), name: String(item.name || '')}))
  if (option.status === 'fulfilled') saved.value = parseSavedActions(option.value.data?.value)
})
onBeforeUnmount(() => { clearTimeout(timer); controller?.abort() })

function addCondition(preset: ConditionPreset) {
  filters.value.push(getFilterObject({...preset.filter, clientKey: newKey()}))
}

function addFields(items: Array<FilterListParam & {cond?: string}>) {
  for (const item of items) {
    const options = getListCond(item.type ?? null)
    filters.value.push(getFilterObject({
      param: item.param, type: item.type ?? null, clientKey: newKey(),
      cond: options.find((option) => option.cond === item.cond)?.cond ?? options[0]?.cond ?? null,
    }))
  }
}

function addAction(preset: ActionPreset) {
  if (!preset.draft) { steps.value = []; return }
  const draft = {...preset.draft}
  const sameField = (other: StepDraft) => draft.kind === 'edit' && other.kind === 'edit' && other.fieldKey === draft.fieldKey && other.editType === draft.editType
  const kept = isExclusiveDraft(draft) ? [] : steps.value.filter((item) => !isExclusiveDraft(item.draft) && !sameField(item.draft))
  steps.value = [...kept, {key: newKey(), draft}]
}

function useRecipe({condition, action}: Recipe) {
  text.value = ''
  filters.value = []
  steps.value = []
  addCondition(condition)
  addAction(action)
  recipeQuery.value = ''
}

function useSaved(item: SavedLibraryAction) {
  const type = mediaTypes.value.find((candidate) => candidate.type === item.mediaKind)
  if (type) mediaTypeId.value = type.id
  text.value = item.text || ''
  filtersJoin.value = item.filtersJoin === 'or' ? 'or' : 'and'
  filters.value = item.filters.map((filter) => getFilterObject({...filter, clientKey: newKey()}))
  steps.value = item.steps.map((draft) => ({key: newKey(), draft: {...draft}}))
}

async function storeSaved(next: SavedLibraryAction[]) {
  try {
    await typedApi.putSetting(SAVED_OPTION, JSON.stringify(next))
    saved.value = next
  } catch (cause) {
    error.value = errorText(cause)
  }
}

async function saveAction() {
  const name = saveName.value.trim()
  if (!name) return
  const item: SavedLibraryAction = JSON.parse(JSON.stringify({
    name, mediaKind: mediaKind.value, text: text.value || '', filtersJoin: filtersJoin.value,
    filters: filters.value.map(({param, type, cond, val}) => ({param, type, cond, val})), steps: steps.value.map(({draft}) => draft),
  }))
  await storeSaved([...saved.value.filter((other) => other.name !== name), item])
  saveName.value = ''
}

const removeSaved = (index: number) => storeSaved(saved.value.filter((_, position) => position !== index))

const dateOpen = ref(false)
const dateValue = ref<unknown>(null)
let onDate: ((value: string) => void) | null = null
function pickDate(value: unknown, done: (value: string) => void) {
  dateValue.value = value || null
  onDate = done
  dateOpen.value = true
}
function setDate(value: unknown) {
  dateOpen.value = false
  if (value) onDate?.(dayjs(value as Date).format('YYYY-MM-DD'))
}

function close() {
  dialogsStore.libraryActions = false
}

async function finish(result: LibraryActionResult, playlist: Extract<StepDraft, {kind: 'playlist'}> | undefined) {
  if (result.kind === 'applied') {
    message.value = t('library_actions.done')
    void pageCommands.reloadItems()
  } else if (result.kind === 'files') {
    for (const batch of chunkIds(result.operations, ORIGINAL_BATCH_MAX_ITEMS)) {
      trackOriginalJob((await originalOperationsApi.create(batch, {continueOnError: true})).data)
    }
    message.value = t('library_actions.queued')
  } else if (result.action === 'show') {
    close()
    await openMediaList({mediaTypeId: mediaTypeId.value, ids: result.ids, scope: {kind: 'libraryActions'}})
  } else if (result.action === 'trash') {
    await runBulkDeleteJob({
      ids: result.ids, permanent: false,
      start: () => typedApi.startMediaDeleteJob({ids: result.ids, permanent: false}),
      onSettled: () => { void pageCommands.reloadItems() },
    })
  } else if (playlist) {
    let id = playlist.playlistId
    if (!id) {
      const name = playlist.name.trim()
      id = Number((await typedApi.createPlaylist({name})).data?.id)
      // Applying again adds to the same playlist.
      playlists.value.push({id, name})
      for (const item of steps.value) if (item.draft.kind === 'playlist') item.draft = {kind: 'playlist', playlistId: id, name}
    }
    const added = await addMediaToPlaylist(id, result.ids)
    notifyPlaylistAdd(added, {title: t('library_actions.playlist'), name: playlist.name, t: (key, params) => t(key, params)})
    void reloadPlaylistsCatalog()
  }
}

async function apply() {
  if (!canApply.value || !preview.value?.id) return
  const {id} = preview.value
  const playlist = steps.value.map((item) => item.draft).find((draft) => draft.kind === 'playlist')
  applying.value = true
  message.value = applyError.value = ''
  let result: LibraryActionResult | undefined
  try {
    result = await libraryActionsApi.apply(id)
    await finish(result, playlist)
  } catch (cause) {
    applyError.value = errorText(cause)
  } finally {
    applying.value = false
  }
  if (!dialogsStore.libraryActions) return
  // A preview works once. Files are still being processed, so checking them again now would show the old names.
  if (result?.kind === 'files' && preview.value) preview.value = {...preview.value, id: null}
  else await loadPreview()
}
</script>

<style scoped>
.library-actions__section {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 18px;
}
.library-actions__section h3 {
  font-size: 0.9375rem;
  font-weight: 600;
}
.library-actions__recipes {
  max-height: 260px;
  margin-top: 4px;
  overflow: auto;
}
.library-actions__items {
  padding-inline-start: 20px;
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}
.library-actions__save {
  max-width: 280px;
}
</style>
