<template>
  <div v-if="counts.total" class="bulk-scrape-process-status" role="tablist">
    <v-chip
      v-for="chip in chips"
      :key="chip.key"
      size="small"
      :color="chip.color"
      :variant="model === chip.key ? 'flat' : (chip.outlined ? 'outlined' : 'tonal')"
      class="bulk-scrape-process-status__chip"
      :class="{'bulk-scrape-process-status__chip--active': model === chip.key}"
      role="tab"
      :aria-selected="model === chip.key"
      @click="select(chip.key)"
    >
      {{ chip.label }}
    </v-chip>
  </div>
</template>

<script setup lang="ts">
import {computed} from 'vue'
import {useI18n} from 'vue-i18n'
import type { BulkScrapeStatusCounts } from '../../utils/bulkScrapeStatusCounts'
import type { BulkScrapeStatusFilter } from '../../utils/bulkScrapeStatusFilter'

const props = defineProps<{
  counts: BulkScrapeStatusCounts
}>()

const model = defineModel<BulkScrapeStatusFilter>({default: 'all'})

const {t} = useI18n()

const chips = computed(() => {
  const entries: Array<{
    key: BulkScrapeStatusFilter
    label: string
    color?: string
    outlined?: boolean
    count: number
  }> = [
    {
      key: 'all',
      label: t('scraper.bulk_status.total', {count: props.counts.total}),
      count: props.counts.total,
    },
    {
      key: 'searching',
      label: t('scraper.bulk_status.searching', {count: props.counts.searching}),
      color: 'info',
      count: props.counts.searching,
    },
    {
      key: 'pending',
      label: t('scraper.bulk_status.pending', {count: props.counts.pending}),
      outlined: true,
      count: props.counts.pending,
    },
    {
      key: 'done',
      label: t('scraper.bulk_status.done', {count: props.counts.done}),
      color: 'success',
      count: props.counts.done,
    },
    {
      key: 'not_found',
      label: t('scraper.bulk_status.not_found', {count: props.counts.notFound}),
      color: 'warning',
      count: props.counts.notFound,
    },
    {
      key: 'review',
      label: t('scraper.bulk_status.review', {count: props.counts.review}),
      color: 'primary',
      count: props.counts.review,
    },
    {
      key: 'error',
      label: t('scraper.bulk_status.error', {count: props.counts.error}),
      color: 'error',
      count: props.counts.error,
    },
    {
      key: 'cancelled',
      label: t('scraper.bulk_status.cancelled', {count: props.counts.cancelled}),
      outlined: true,
      count: props.counts.cancelled,
    },
  ]
  return entries.filter((chip) => chip.key === 'all' || chip.count > 0)
})

function select(key: BulkScrapeStatusFilter) {
  model.value = key
}
</script>

<style scoped>
.bulk-scrape-process-status {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  padding: 12px 16px 8px;
}

.bulk-scrape-process-status__chip {
  font-size: 12px;
  cursor: pointer;
}

.bulk-scrape-process-status__chip--active {
  box-shadow: 0 0 0 1px currentColor inset;
}
</style>
