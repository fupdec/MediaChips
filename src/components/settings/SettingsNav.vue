<template>
  <nav class="settings-nav" aria-label="Settings sections">
    <v-list
      v-model:selected="selected"
      color="primary"
      density="comfortable"
      lines="one"
      nav
      class="settings-nav__list"
      :class="{'settings-nav__list--compact': compact}"
    >
      <template v-for="(item, index) in items" :key="item.value">
        <div
          v-if="index > 0 && groupFor(item) !== groupFor(items[index - 1])"
          class="settings-nav__group-gap"
          aria-hidden="true"
        ></div>
        <v-list-item
          :id="item.docId"
          :value="item.value"
          @click="emit('select-tab')"
          :slim="compact"
          class="settings-nav__item"
        >
          <template #prepend>
            <span class="settings-nav__icon" aria-hidden="true">
              <v-icon :icon="item.icon" size="20"/>
            </span>
          </template>
          <v-list-item-title>{{ t(item.labelKey) }}</v-list-item-title>
        </v-list-item>
      </template>
    </v-list>
  </nav>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'

export interface SettingsNavItem {
  value: string
  icon: string
  labelKey: string
  descKey: string
  docId?: string
}

const props = defineProps<{
  modelValue: string
  items: SettingsNavItem[]
}>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
  'select-tab': []
}>()

const {t} = useI18n()
const {smAndDown} = useDisplay()

const groups = new Map<string, string>([
  ['general', 'interface'],
  ['appearance', 'interface'],
  ['viewing', 'interface'],
  ['library', 'media'],
  ['processing', 'media'],
  ['maintenance', 'media'],
  ['copies', 'storage'],
  ['connections', 'storage'],
  ['database', 'storage'],
  ['plugins', 'extensions'],
  ['about', 'extensions'],
])

// Additional navigation entries are contributed by plugins and appended at the end.
function groupFor(item: SettingsNavItem): string {
  return groups.get(item.value) || 'extensions'
}

const compact = computed(() => smAndDown.value)

const selected = computed({
  get: () => [props.modelValue],
  set: (value: string[]) => {
    const next = value[0]
    if (next && next !== props.modelValue) {
      emit('update:modelValue', next)
    }
  },
})
</script>

<style scoped>
.settings-nav__group-gap {
  height: 16px;
}

.settings-nav__list {
  overflow: visible;
  background: transparent;
  padding: 0;
}

.settings-nav__item {
  /* Override Vuetify .v-list--nav margin-top: 4px so every row gap is exactly 6px. */
  margin-top: 0 !important;
  margin-bottom: 6px;
  border-radius: 10px;
  min-height: 48px;
  align-items: center;
  padding-block: 8px;
}

.settings-nav__item :deep(.v-list-item__overlay),
.settings-nav__item :deep(.v-list-item__underlay) {
  border-radius: 10px;
}

.settings-nav__item.v-list-item--active {
  background: rgba(var(--v-theme-primary), .1);
}

.settings-nav__item.v-list-item--active :deep(.v-list-item__overlay) {
  opacity: 0;
}

.settings-nav__item :deep(.v-list-item__prepend),
.settings-nav__item.v-list-item--two-line :deep(.v-list-item__prepend),
.settings-nav__item.v-list-item--three-line :deep(.v-list-item__prepend) {
  margin-top: 0 !important;
  padding-top: 0 !important;
  align-self: center !important;
}

.settings-nav__item :deep(.v-list-item__spacer) {
  width: 12px;
}

.settings-nav__icon {
  display: grid;
  place-items: center;
  flex: 0 0 30px;
  width: 30px;
  height: 30px;
  border-radius: 8px;
  background: rgba(var(--v-theme-primary), .12);
  color: rgb(var(--v-theme-primary));
}

.settings-nav__item.v-list-item--active .settings-nav__icon {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.settings-nav__item :deep(.v-list-item-title) {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.3;
  margin-bottom: 0;
  color: rgba(var(--v-theme-on-surface), 0.92);
}

.settings-nav__list--compact .settings-nav__item {
  min-height: 44px;
  padding-block: 8px;
  margin-bottom: 4px;
}

.settings-nav__list--compact .settings-nav__item :deep(.v-list-item-title) {
  margin-bottom: 0;
}
</style>
