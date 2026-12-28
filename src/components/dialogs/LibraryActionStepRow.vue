<template>
  <div v-if="draft.kind === 'edit' && field" class="editing editing--sections editing--inspector">
    <BulkEditFieldCard
      compact
      show-icons
      :field="field"
      :edit-type="draft.editType"
      :all-modes="modes"
      :value="draft.value as never"
      @set-mode="$event ? patch({editType: $event}) : emit('remove')"
      @update:value="patch({value: $event})"
      @pick-date="emit('pick-date')"
      @clear-date="patch({value: null})"
    />
  </div>

  <div v-else class="action-step">
    <v-icon :icon="ICONS[draft.kind] || 'mdi-tag'" size="18"/>
    <div class="action-step__body">
      <span class="action-step__title">{{ title }}</span>

      <v-select
        v-if="draft.kind === 'tags_from'"
        :model-value="draft.metaId"
        :items="[{title: t('library_actions.all_categories'), value: null}, ...tagFields.map((item) => ({title: item.name, value: item.key}))]"
        v-bind="INPUT"
        @update:model-value="patch({metaId: $event})"
      />

      <template v-else-if="draft.kind === 'rename'">
        <v-btn-toggle
          :model-value="draft.mode" mandatory density="compact" variant="outlined" divided rounded="lg"
          @update:model-value="patch({mode: $event})"
        >
          <v-btn v-for="mode in RENAME_MODES" :key="mode.value" :value="mode.value" size="small">
            {{ mode.text || t(`library_actions.rename_${mode.value}`) }}
          </v-btn>
        </v-btn-toggle>
        <v-text-field
          v-if="draft.mode === 'template'" :model-value="draft.template" :label="t('library_actions.rename_template')"
          v-bind="INPUT" @update:model-value="patch({template: $event})"
        />
        <TokenChips v-if="draft.mode === 'template'" :categories="tagFields.map((item) => item.name)" @pick="patch({template: draft.template + $event})"/>
        <div v-if="draft.mode === 'replace'" class="d-flex ga-2">
          <v-text-field :model-value="draft.find" :label="t('library_actions.find_text')" v-bind="INPUT" @update:model-value="patch({find: $event})"/>
          <v-text-field :model-value="draft.replace" :label="t('library_actions.replace_with')" v-bind="INPUT" @update:model-value="patch({replace: $event})"/>
        </div>
      </template>

      <template v-else-if="draft.kind === 'move'">
        <v-text-field
          :model-value="draft.folder" :label="t('library_actions.folder')" v-bind="INPUT"
          append-inner-icon="mdi-folder-search-outline"
          @click:append-inner="browsing = true"
          @update:model-value="patch({folder: $event})"
        />
        <v-text-field
          :model-value="draft.subfolders" :label="t('library_actions.subfolders')" v-bind="INPUT"
          @update:model-value="patch({subfolders: $event})"
        />
        <TokenChips
          :categories="tagFields.map((item) => item.name)"
          @pick="patch({subfolders: draft.subfolders ? `${draft.subfolders}/${$event}` : $event})"
        />
        <DialogBrowseFolder v-if="browsing" v-model="browsing" :initial-path="draft.folder" @select="patch({folder: $event})"/>
      </template>

      <v-combobox
        v-else-if="draft.kind === 'playlist'"
        :model-value="playlistValue"
        :items="playlists" item-title="name" item-value="id" return-object
        :label="t('library_actions.playlist_name')" v-bind="INPUT"
        @update:model-value="setPlaylist"
      />
    </div>
    <v-btn icon="mdi-close" size="x-small" variant="text" :aria-label="t('common.remove')" @click="emit('remove')"/>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import BulkEditFieldCard from '@/components/dialogs/BulkEditFieldCard.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import TokenChips from '@/components/dialogs/LibraryActionTokens.vue'
import type {BulkEditField, BulkEditMode} from '@/composable/useBulkMetaEdit'
import type {StepDraft} from '@/utils/libraryActionPresets'

const props = defineProps<{
  draft: StepDraft
  fields: BulkEditField[]
  playlists: Array<{id: number; name: string}>
}>()
const emit = defineEmits<{'update:draft': [draft: StepDraft]; remove: []; 'pick-date': []}>()
const {t} = useI18n()
const browsing = ref(false)

const INPUT = {density: 'compact', variant: 'outlined', hideDetails: true} as const
const ICONS: Partial<Record<StepDraft['kind'], string>> = {
  rating_shift: 'mdi-star-half-full', tags_from: 'mdi-tag-text-outline', rename: 'mdi-form-textbox',
  move: 'mdi-folder-move-outline', playlist: 'mdi-playlist-plus', trash: 'mdi-delete-outline',
}
/** Letter case explains itself in any language. */
const RENAME_MODES = [
  {value: 'template'}, {value: 'replace'}, {value: 'clean'}, {value: 'lower', text: 'abc'}, {value: 'upper', text: 'ABC'}, {value: 'title', text: 'Abc'},
] as Array<{value: string; text?: string}>

const field = computed(() => {
  const {draft} = props
  return draft.kind === 'edit' ? props.fields.find((item) => item.key === draft.fieldKey) : undefined
})
const tagFields = computed(() => props.fields.filter((item) => item.type === 'array'))
const modes = computed((): BulkEditMode[] => [
  {type: 0, icon: 'mdi-close', color: 'info', label: t('common.remove')},
  {type: 1, icon: 'mdi-close-circle-outline', color: 'error', label: t('bulk_editing.mode_delete')},
  {type: 2, icon: 'mdi-reload-alert', color: 'warning', label: t('bulk_editing.mode_replace')},
  {type: 3, icon: 'mdi-plus-circle-outline', color: 'success', label: t('bulk_editing.mode_add_short')},
  {type: 4, icon: 'mdi-minus-circle-outline', color: 'deep-orange', label: t('bulk_editing.mode_remove_short')},
])
const title = computed(() => {
  const {draft} = props
  if (draft.kind === 'rating_shift') return `${t('meta.default_names.rating')}: ${draft.delta > 0 ? '+' : '−'}${Math.abs(draft.delta)}`
  if (draft.kind === 'tags_from') return t(`library_actions.tags_from_${draft.source}`)
  return draft.kind === 'edit' ? '' : t(`library_actions.${draft.kind}`)
})

const playlistValue = computed(() => {
  const {draft} = props
  if (draft.kind !== 'playlist') return null
  return props.playlists.find((item) => item.id === draft.playlistId) ?? draft.name
})

function patch(change: Record<string, unknown>) {
  emit('update:draft', {...props.draft, ...change} as StepDraft)
}

function setPlaylist(value: unknown) {
  const picked = value && typeof value === 'object' ? value as {id: number; name: string} : null
  // A typed name of an existing playlist means that playlist.
  const existing = picked ?? props.playlists.find((item) => item.name === String(value ?? '').trim())
  patch(existing ? {playlistId: existing.id, name: existing.name} : {playlistId: null, name: String(value ?? '')})
}
</script>

<style scoped>
.action-step {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 8px 10px;
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), 0.04);
}
.action-step__body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}
.action-step__title {
  font-size: 0.875rem;
}
</style>
