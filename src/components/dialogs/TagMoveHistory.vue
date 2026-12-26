<template>
  <v-dialog v-model="open" width="720" scrollable :persistent="busy">
    <template #activator="{props}">
      <v-btn v-bind="props" variant="tonal" rounded="pill" prepend-icon="mdi-history" :disabled="disabled">
        {{ t('media.organize.history') }}
      </v-btn>
    </template>
    <v-card rounded="xl">
      <v-card-title class="d-flex align-center">
        {{ t('media.organize.history') }}
        <v-spacer />
        <v-btn icon="mdi-refresh" variant="text" :aria-label="t('folders_browser.refresh')" :disabled="busy" @click="refresh" />
        <v-btn icon="mdi-close" variant="text" :aria-label="t('common.close')" :disabled="busy" @click="open = false" />
      </v-card-title>
      <v-card-text>
        <v-alert type="info" variant="tonal" class="mb-3">{{ t('media.organize.undo_hint') }}</v-alert>
        <v-progress-linear v-if="busy" indeterminate />
        <v-alert v-if="error" type="error">{{ t('originals.errors.operation_failed') }}</v-alert>
        <p v-else-if="!busy && !groups.length">{{ t('originals.empty_title') }}</p>
        <v-expansion-panels v-model="expanded" @update:model-value="confirmed = false">
          <v-expansion-panel v-for="group in groups" :key="group.id" :value="group.id">
            <v-expansion-panel-title>
              {{ new Date(group.createdAt).toLocaleString() }} · {{ t('originals.selected_count', {count: group.rows.length}) }}
            </v-expansion-panel-title>
            <v-expansion-panel-text>
              <v-virtual-scroll :items="group.rows" max-height="340">
                <template #default="{item: row}">
                  <div class="py-2 border-b text-caption" style="overflow-wrap: anywhere">
                    <div>{{ row.item.source?.key || row.item.organize?.source }}</div>
                    <div>→ {{ row.item.target?.key }}</div>
                    <strong>{{ t('originals.item_states.' + row.item.state) }}</strong>
                    <span v-if="row.attempt"> · {{ t('common.restore') }} · {{ t('originals.item_states.' + row.attempt.state) }}</span>
                    <div v-if="row.attempt?.error || row.item.error" class="text-error">
                      {{ errorText(row.attempt?.error || row.item.error) }}
                    </div>
                  </div>
                </template>
              </v-virtual-scroll>
              <template v-if="group.requests.length">
                <v-checkbox v-model="confirmed" hide-details :disabled="busy"
                  :label="t('media.organize.undo_confirm', {count: group.requests.length})" />
                <v-btn color="primary" prepend-icon="mdi-undo" :disabled="busy || !confirmed" @click="restore(group)">
                  {{ t('common.restore') }}
                </v-btn>
              </template>
            </v-expansion-panel-text>
          </v-expansion-panel>
        </v-expansion-panels>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {originalOperationsApi} from '@/services/typedApi/originalOperations'
import {tagMoveHistory} from '@/services/tagMoveHistory'
import {useOperationsStore} from '@/stores/operations'
import {useItemsListSync} from '@/composable/itemsListSync'
import {useAppStore} from '@/stores/app'

defineProps<{disabled: boolean}>()
const {t, te} = useI18n()
const operations = useOperationsStore()
const app = useAppStore()
const sync = useItemsListSync()
const open = ref(false)
const busy = ref(false)
const error = ref(false)
const confirmed = ref(false)
const expanded = ref<string>()
const groups = ref<ReturnType<typeof tagMoveHistory>>([])
const errorText = (code?: string) => code && te('originals.errors.' + code)
  ? t('originals.errors.' + code) : t('originals.errors.operation_failed')

watch(() => app.dbPath, () => { open.value = false })
watch(open, value => {
  expanded.value = undefined
  if (value) void refresh()
})

async function refresh() {
  busy.value = true
  confirmed.value = false
  error.value = false
  groups.value = []
  try {
    groups.value = tagMoveHistory((await originalOperationsApi.jobs()).data)
  } catch {
    error.value = true
  } finally {
    busy.value = false
  }
}

async function restore(group: ReturnType<typeof tagMoveHistory>[number]) {
  if (!confirmed.value || busy.value || expanded.value !== group.id) return
  busy.value = true
  confirmed.value = false
  try {
    operations.moving.items = group.requests
    operations.moving.ids = []
    operations.moving.callback = ids => { sync.getItemsFromDb({ids, type: 'media'}) }
    await operations.moveFiles()
    await refresh()
    expanded.value = group.id
  } catch {
    error.value = true
  } finally {
    busy.value = false
  }
}
</script>
