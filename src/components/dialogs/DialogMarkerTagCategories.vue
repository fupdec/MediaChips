<template>
  <v-dialog v-model="open" :attach="attach" max-width="540" :z-index="4100" scrollable @keydown.enter.stop>
    <v-card rounded="xl" class="marker-categories-dialog">
      <DialogHeader icon="filter-cog-outline" :header="t('player.mark_dialog.tag_categories')" closable @close="open = false"/>
      <v-card-text class="marker-categories-dialog__content">
        <p class="marker-categories-dialog__hint">{{ t('player.mark_dialog.tag_categories_hint') }}</p>

        <div class="marker-categories-dialog__all" :class="{'is-active': all}">
          <span class="marker-categories-dialog__all-icon" aria-hidden="true">
            <v-icon icon="mdi-tag-multiple-outline" size="22"/>
          </span>
          <v-switch
            v-model="all"
            :label="t('player.mark_dialog.all_tag_categories')"
            :disabled="saving"
            color="primary"
            density="compact"
            hide-details
            inset
          />
        </div>

        <v-text-field
          v-model="search"
          :placeholder="t('all_tags.search_categories')"
          :aria-label="t('all_tags.search_categories')"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="compact"
          rounded="lg"
          hide-details
          clearable
          class="marker-categories-dialog__search"
        />

        <div class="marker-categories-dialog__list">
          <label
            v-for="category in filteredCategories"
            :key="category.id"
            class="marker-categories-dialog__category"
            :class="{'is-selected': all || selected.includes(category.id), 'is-disabled': all || saving}"
          >
            <span class="marker-categories-dialog__category-icon" aria-hidden="true">
              <v-icon :icon="`mdi-${String(category.icon || 'tag-outline').replace(/^mdi-/, '')}`" size="20"/>
            </span>
            <span class="marker-categories-dialog__category-name">{{ category.name }}</span>
            <input
              v-model="selected"
              type="checkbox"
              :value="category.id"
              :disabled="all || saving"
              :aria-label="category.name"
            >
            <v-icon
              :icon="all || selected.includes(category.id) ? 'mdi-checkbox-marked' : 'mdi-checkbox-blank-outline'"
              size="22"
              class="marker-categories-dialog__check"
              aria-hidden="true"
            />
          </label>
          <div v-if="!filteredCategories.length" class="marker-categories-dialog__empty">
            <v-icon icon="mdi-tag-search-outline" size="32" class="mb-2"/>
            <span>{{ t(categories.length ? 'all_tags.no_categories_filtered' : 'all_tags.no_categories') }}</span>
          </div>
        </div>
      </v-card-text>
      <v-card-actions class="marker-categories-dialog__actions">
        <span class="marker-categories-dialog__count">{{ selectedCount }} / {{ categories.length }}</span>
        <v-spacer/>
        <v-btn :text="t('common.cancel')" :disabled="saving" rounded="lg" @click="open = false"/>
        <v-btn :text="t('common.apply')" :loading="saving" color="primary" variant="flat" rounded="lg" prepend-icon="mdi-check" @click="save"/>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {typedApi} from '@/services/typedApi'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {parseMarkerCategories} from '@/utils/markerTagCategories'

defineProps<{attach?: string}>()
const open = defineModel<boolean>({default: false})
const {t} = useI18n()
const app = useAppStore()
const settings = useSettingsStore()
const all = ref(true)
const selected = ref<number[]>([])
const saving = ref(false)
const search = ref('')
const categories = computed(() => app.meta.filter((meta) => meta.type === 'array'))
const filteredCategories = computed(() => {
  const query = String(search.value || '').trim().toLocaleLowerCase()
  return categories.value.filter((category) => String(category.name || '').toLocaleLowerCase().includes(query))
})
const selectedCount = computed(() => all.value ? categories.value.length
  : categories.value.filter((category) => selected.value.includes(category.id)).length)
watch(open, (value) => {
  if (!value) return
  search.value = ''
  const ids = parseMarkerCategories(settings.marker_tag_categories)
  all.value = ids === null
  selected.value = ids ?? categories.value.map((meta) => meta.id)
})
async function save() {
  saving.value = true
  const value = JSON.stringify(all.value ? null : selected.value)
  try {
    await typedApi.putSetting('marker_tag_categories', value)
    settings.marker_tag_categories = value
    open.value = false
  } catch (error) {
    void notifyRequestError(error)
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.marker-categories-dialog__content {
  padding: 20px 24px 12px !important;
}

.marker-categories-dialog__hint {
  margin: 0 0 18px;
  color: rgba(var(--v-theme-on-surface), 0.65);
  font-size: 0.875rem;
  line-height: 1.6;
}

.marker-categories-dialog__all {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 4px 14px;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 14px;
  margin-bottom: 18px;
  transition: background-color 0.15s, border-color 0.15s;
}

.marker-categories-dialog__all.is-active {
  background: rgba(var(--v-theme-primary), 0.06);
  border-color: rgba(var(--v-theme-primary), 0.25);
}

.marker-categories-dialog__all-icon {
  color: rgb(var(--v-theme-primary));
}

.marker-categories-dialog__all :deep(.v-switch) {
  flex: 1;
  min-width: 0;
}

.marker-categories-dialog__all :deep(.v-selection-control) {
  flex-direction: row-reverse;
  justify-content: space-between;
  gap: 12px;
}

.marker-categories-dialog__all :deep(.v-label) {
  opacity: 1;
  font-size: 0.875rem;
  font-weight: 600;
}

.marker-categories-dialog__search {
  margin-bottom: 12px;
}

.marker-categories-dialog__list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.marker-categories-dialog__category {
  position: relative;
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 54px;
  padding: 10px 14px;
  border: 1px solid transparent;
  border-radius: 12px;
  background: rgba(var(--v-theme-on-surface), 0.035);
  cursor: pointer;
  transition: background-color 0.15s, border-color 0.15s;
}

.marker-categories-dialog__category:hover:not(.is-disabled) {
  background: rgba(var(--v-theme-primary), 0.08);
}

.marker-categories-dialog__category.is-selected {
  border-color: rgba(var(--v-theme-primary), 0.2);
  background: rgba(var(--v-theme-primary), 0.05);
}

.marker-categories-dialog__category:focus-within {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.marker-categories-dialog__category.is-disabled {
  cursor: default;
  opacity: 0.55;
}

.marker-categories-dialog__category-icon {
  display: grid;
  place-items: center;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.marker-categories-dialog__category-name {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
  font-size: 0.875rem;
}

.marker-categories-dialog__category input {
  position: absolute;
  width: 1px;
  height: 1px;
  opacity: 0;
}

.marker-categories-dialog__check {
  flex-shrink: 0;
  color: rgba(var(--v-theme-on-surface), 0.35);
}

.is-selected .marker-categories-dialog__check {
  color: rgb(var(--v-theme-primary));
}

.marker-categories-dialog__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 32px 16px;
  text-align: center;
  color: rgba(var(--v-theme-on-surface), 0.55);
  font-size: 0.875rem;
}

.marker-categories-dialog__actions {
  padding: 16px 24px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.08);
  gap: 8px;
}

.marker-categories-dialog__count {
  color: rgba(var(--v-theme-on-surface), 0.55);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
}
</style>
