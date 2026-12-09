<template>
  <div class="history-value" :class="{'history-value--empty': value == null || value === ''}">
    <template v-if="value == null">{{ t('change_history.no_value') }}</template>
    <template v-else-if="value === ''">{{ t('change_history.empty_value') }}</template>
    <template v-else-if="typeof value === 'boolean'">{{ t(value ? 'change_history.present' : 'change_history.absent') }}</template>
    <HistoryValue v-else-if="isWrappedValue(value)" :value="value.value" :field="field" />
    <time v-else-if="formattedDate" :datetime="String(value)" :title="String(value)">{{ formattedDate }}</time>
    <dl v-else-if="recordEntries.length" class="history-value__properties">
      <div v-for="[key, entry] in recordEntries" :key="key">
        <dt>{{ te(`change_history.fields.${key}`) ? t(`change_history.fields.${key}`) : key }}</dt>
        <dd><HistoryValue :value="entry" :field="key" /></dd>
      </div>
    </dl>
    <template v-else>{{ typeof value === 'object' ? JSON.stringify(value, null, 2) : String(value) }}</template>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import {historyDate} from '@/utils/historyDate'

const props = defineProps<{value: unknown; field?: string}>()
const recordEntries = computed(() => props.value !== null && typeof props.value === 'object' && !Array.isArray(props.value) ? Object.entries(props.value) : [])
const {t, te, locale} = useI18n()
const formattedDate = computed(() => historyDate(props.value, props.field, locale.value))

function isWrappedValue(value: unknown): value is {value: unknown} {
  return value !== null && typeof value === 'object' && Object.keys(value).length === 1 && 'value' in value
}
</script>

<style scoped>
.history-value { min-width: 0; max-height: 240px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; font-size: .8125rem; line-height: 1.65; }
.history-value--empty { color: rgba(var(--v-theme-on-surface), .5); }
.history-value__properties { margin: 0; white-space: normal; }
.history-value__properties > div { display: grid; grid-template-columns: minmax(70px, 1fr) minmax(0, 2fr); gap: 12px; padding: 6px 0; }
.history-value__properties > div + div { border-top: 1px solid rgba(var(--v-theme-on-surface), .08); }
dt { color: rgba(var(--v-theme-on-surface), .6); font-size: .75rem; }
dd { min-width: 0; margin: 0; }
</style>
