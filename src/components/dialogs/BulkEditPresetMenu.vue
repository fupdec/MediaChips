<template>
  <v-menu v-model="open" :close-on-content-click="false" location="bottom end" offset="6">
    <template #activator="{props: activator}">
      <v-btn
        v-bind="activator" class="bulk-presets-button" variant="tonal" rounded="lg" height="38"
        prepend-icon="mdi-bookmark-multiple-outline" append-icon="mdi-chevron-down" :active="open" :disabled="!loaded"
      >
        {{ t('bulk_editing.presets') }}
        <span v-if="presets.length" class="bulk-presets__count">{{ presets.length }}</span>
      </v-btn>
    </template>
    <v-card class="bulk-presets" rounded="xl">
      <v-list v-if="presets.length" density="compact" class="bulk-presets__list" :aria-label="t('bulk_editing.presets')">
        <v-list-item v-for="(preset, index) in presets" :key="preset.name" class="bulk-presets__item" rounded="lg" @click="pick(preset)">
          <template #prepend>
            <span class="bulk-presets__icon"><v-icon :icon="summary(preset).icon" size="18"/></span>
          </template>
          <v-list-item-title :title="preset.name">{{ preset.name }}</v-list-item-title>
          <v-list-item-subtitle>{{ summary(preset).text }}</v-list-item-subtitle>
          <template #append>
            <v-btn
              class="bulk-presets__remove" icon="mdi-trash-can-outline" size="x-small" variant="text"
              :disabled="busy" :title="t('common.remove')" :aria-label="`${t('common.remove')}: ${preset.name}`"
              @click.stop="store(presets.filter((_, position) => position !== index))"
            />
          </template>
        </v-list-item>
      </v-list>
      <div v-else class="bulk-presets__empty">
        <v-icon icon="mdi-bookmark-outline" size="28" aria-hidden="true"/>
        {{ t('bulk_editing.presets_empty') }}
      </div>
      <div v-if="canSave" class="bulk-presets__save">
        <v-text-field
          v-model="name" :placeholder="t('bulk_editing.preset_save')" :aria-label="t('bulk_editing.preset_save')"
          density="compact" variant="outlined" rounded="lg" hide-details :disabled="busy"
          @keydown.enter.prevent="save"
        />
        <v-btn
          color="primary" variant="flat" rounded="lg" height="40" :loading="busy" :disabled="!name?.trim()"
          @click="save"
        >
          {{ t('common.save') }}
        </v-btn>
      </div>
      <v-alert v-if="error" type="error" variant="tonal" density="compact" rounded="lg" class="ma-3 mt-0">{{ error }}</v-alert>
    </v-card>
  </v-menu>
</template>

<script setup lang="ts">
import {onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {parsePresets, type BulkEditPreset, type BulkEditPresetContent} from '@/utils/bulkEditPresets'

const OPTION = 'bulkEdit.presets'

const props = defineProps<{canSave: boolean; capture: () => BulkEditPresetContent}>()
const emit = defineEmits<{pick: [preset: BulkEditPreset]}>()
const {t} = useI18n()

const presets = ref<BulkEditPreset[]>([])
/** Until the stored list is known, saving would overwrite it. */
const loaded = ref(false)
const open = ref(false)
const busy = ref(false)
const name = ref('')
const error = ref('')

onMounted(async () => {
  try {
    presets.value = parsePresets((await typedApi.getSetting(OPTION)).data?.value)
    loaded.value = true
  } catch (cause) {
    console.error('Error loading saved bulk edits:', cause)
  }
})

async function store(next: BulkEditPreset[]) {
  if (busy.value) return false
  busy.value = true
  error.value = ''
  try {
    await typedApi.putSetting(OPTION, JSON.stringify(next))
    presets.value = next
    return true
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : String(cause)
    return false
  } finally {
    busy.value = false
  }
}

async function save() {
  const title = name.value?.trim()
  if (!title || !props.canSave) return
  if (await store([...presets.value.filter((preset) => preset.name !== title), {name: title, ...props.capture()}])) name.value = ''
}

/** What a saved set does, so that sets can be told apart without applying them. */
function summary({fields, tagSources, file}: BulkEditPreset) {
  if (file) {
    return {
      icon: file.kind === 'move' ? 'mdi-folder-move-outline' : 'mdi-form-textbox',
      text: t(`library_actions.${file.kind}`),
    }
  }
  return {
    icon: fields.length ? 'mdi-form-select' : 'mdi-tag-text-outline',
    text: [
      fields.length ? `${t('bulk_editing.tab_fields')}: ${fields.length}` : '',
      tagSources.length ? t('bulk_editing.tag_sources') : '',
    ].filter(Boolean).join(' · '),
  }
}

function pick(preset: BulkEditPreset) {
  open.value = false
  emit('pick', preset)
}
</script>

<style scoped>
.bulk-presets-button {
  text-transform: none;
  letter-spacing: normal;
}
.bulk-presets__count {
  min-width: 20px;
  margin-inline-start: 8px;
  padding: 2px 6px;
  border-radius: 999px;
  background: rgba(var(--v-theme-primary), 0.14);
  color: rgb(var(--v-theme-primary));
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}
.bulk-presets {
  display: flex;
  flex-direction: column;
  width: 360px;
  max-width: calc(100vw - 32px);
  border: 1px solid rgba(var(--v-theme-on-surface), 0.1);
}
.bulk-presets__list {
  max-height: 320px;
  padding: 8px;
  overflow-y: auto;
}
.bulk-presets__item {
  min-height: 52px;
}
.bulk-presets__icon {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  margin-inline-end: 12px;
  border-radius: 10px;
  background: rgba(var(--v-theme-primary), 0.1);
  color: rgb(var(--v-theme-primary));
}
.bulk-presets__remove {
  opacity: 0.55;
}
.bulk-presets__remove:hover,
.bulk-presets__remove:focus-visible {
  color: rgb(var(--v-theme-error));
  opacity: 1;
}
.bulk-presets__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 24px 16px;
  color: rgba(var(--v-theme-on-surface), 0.62);
  font-size: 0.8125rem;
  text-align: center;
}
.bulk-presets__save {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.08);
}
</style>
