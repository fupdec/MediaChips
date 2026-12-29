<template>
  <v-dialog :model-value="true" max-width="520" :persistent="saving" @update:model-value="close">
    <v-card :title="t('context_menu.bulk_edit')" :subtitle="t('markers.selected_count', {count: ids.length})">
      <v-card-text class="d-flex flex-column ga-4">
        <v-btn-toggle v-model="mode" mandatory color="primary" density="comfortable" variant="tonal">
          <v-btn value="note" prepend-icon="mdi-bookmark-outline">{{ t('common.text') }} / {{ t('player.mark_dialog.mark_icon') }}</v-btn>
          <v-btn value="tag" prepend-icon="mdi-tag-outline">{{ t('player.mark_dialog.tag_type') }}</v-btn>
        </v-btn-toggle>
        <template v-if="mode === 'note'">
          <v-text-field v-model="text" :label="t('common.text')" clearable hide-details/>
          <div class="d-flex flex-wrap ga-1">
            <v-btn
              v-for="preset in BOOKMARK_ICON_PRESETS"
              :key="preset"
              :icon="'mdi-' + preset"
              :aria-label="preset"
              :aria-pressed="icon === preset"
              :variant="icon === preset ? 'flat' : 'tonal'"
              color="primary"
              size="small"
              @click="icon = icon === preset ? undefined : preset"
            />
          </div>
        </template>
        <MetaInputMixedTags
          v-else
          v-model="keys"
          :meta-ids="categories"
          :label="t('player.mark_dialog.tag_type')"
          single
          hide-details
        />
        <div class="text-body-2 text-medium-emphasis">{{ t('markers.bulk_hint') }}</div>
        <v-alert v-if="failed" type="error">{{ t('player.mark_dialog.save_failed') }}</v-alert>
      </v-card-text>
      <v-card-actions>
        <v-spacer/>
        <v-btn :disabled="saving" @click="close">{{ t('common.cancel') }}</v-btn>
        <v-btn color="primary" variant="flat" :loading="saving" :disabled="!valid" @click="save">
          {{ t('common.save') }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {BOOKMARK_ICON_PRESETS} from '@shared/markIcons'
import type {BulkMarksRequest} from '@shared/bulkMarks'
import MetaInputMixedTags from '@/components/meta/input/MetaInputMixedTags.vue'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {filterMarkerCategories} from '@/utils/markerTagCategories'
import {typedApi} from '@/services/typedApi'

const props = defineProps<{ids: number[]}>()
const emit = defineEmits<{close: [], saved: []}>()
const {t} = useI18n()
const app = useAppStore()
const settings = useSettingsStore()
const categories = computed(() => filterMarkerCategories(
  app.meta.filter(meta => meta.type === 'array').map(meta => Number(meta.id)),
  settings.marker_tag_categories,
))
const mode = ref('note')
const keys = ref<string[]>([])
const tagId = computed(() => Number(keys.value[0]?.split(':')[1]))
const text = ref<string | null>('')
const icon = ref<BulkMarksRequest['icon']>()
const valid = computed(() => mode.value === 'tag' ? tagId.value > 0 : Boolean(text.value?.trim() || icon.value))
const saving = ref(false)
const failed = ref(false)

function close() {
  if (!saving.value) emit('close')
}

async function save() {
  if (!valid.value || saving.value) return
  saving.value = true
  failed.value = false
  try {
    await typedApi.bulkEditMarks(mode.value === 'tag'
      ? {ids: props.ids, tagId: tagId.value}
      : {ids: props.ids, text: text.value?.trim() || undefined, icon: icon.value})
    emit('saved')
  } catch {
    failed.value = true
  } finally {
    saving.value = false
  }
}
</script>
