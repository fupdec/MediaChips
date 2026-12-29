<template>
  <div class="action-step">
    <span class="action-step__icon" aria-hidden="true"><v-icon :icon="ICONS[draft.kind]" size="18"/></span>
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
        <div class="action-step__modes" role="group" :aria-label="t('library_actions.rename')">
          <v-chip
            v-for="mode in RENAME_MODES" :key="mode.value" size="small" label
            :color="draft.mode === mode.value ? 'primary' : undefined"
            :variant="draft.mode === mode.value ? 'flat' : 'tonal'"
            :aria-pressed="draft.mode === mode.value"
            @click="patch({mode: mode.value})"
          >
            {{ mode.text || t(`library_actions.rename_${mode.value}`) }}
          </v-chip>
        </div>
        <v-text-field
          v-if="draft.mode === 'template'" :model-value="draft.template" :label="t('library_actions.rename_template')"
          v-bind="INPUT" @update:model-value="patch({template: $event})"
        />
        <TokenChips v-if="draft.mode === 'template'" :categories="tagFields.map((item) => item.name)" @pick="patch({template: draft.template + $event})"/>
        <div v-if="draft.mode === 'replace'" class="action-step__pair">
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
    </div>
    <v-btn icon="mdi-close" size="x-small" variant="text" :aria-label="t('common.remove')" @click="emit('remove')"/>
  </div>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import TokenChips from '@/components/dialogs/LibraryActionTokens.vue'
import type {BulkEditField} from '@/composable/useBulkMetaEdit'
import type {StepDraft} from '@/utils/bulkEditSteps'

const props = defineProps<{draft: StepDraft; fields: BulkEditField[]}>()
const emit = defineEmits<{'update:draft': [draft: StepDraft]; remove: []}>()
const {t} = useI18n()
const browsing = ref(false)

const INPUT = {density: 'compact', variant: 'outlined', rounded: 'lg', hideDetails: true} as const
const ICONS: Record<StepDraft['kind'], string> = {
  tags_from: 'mdi-tag-text-outline', rename: 'mdi-form-textbox', move: 'mdi-folder-move-outline',
}
/** Letter case explains itself in any language. */
const RENAME_MODES = [
  {value: 'template'}, {value: 'replace'}, {value: 'clean'}, {value: 'lower', text: 'abc'}, {value: 'upper', text: 'ABC'}, {value: 'title', text: 'Abc'},
] as Array<{value: string; text?: string}>

const tagFields = computed(() => props.fields.filter((item) => item.type === 'array'))
const title = computed(() => props.draft.kind === 'tags_from'
  ? t(`library_actions.tags_from_${props.draft.source}`)
  : t(`library_actions.${props.draft.kind}`))

function patch(change: Record<string, unknown>) {
  emit('update:draft', {...props.draft, ...change} as StepDraft)
}
</script>

<style scoped>
.action-step {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 10px;
  border: 1px solid rgba(var(--v-theme-primary), 0.28);
  border-radius: 14px;
  background: rgba(var(--v-theme-primary), 0.05);
}
.action-step__icon {
  display: inline-grid;
  flex: 0 0 auto;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), 0.14);
  color: rgb(var(--v-theme-primary));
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
  font-weight: 500;
  line-height: 28px;
}
.action-step__modes {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.action-step__pair {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
  gap: 8px;
}
</style>
