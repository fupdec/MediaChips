<template>
  <v-dialog
    v-if="dialog"
    @update:model-value="close"
    :model-value="dialog"
    width="800"
  >
    <v-card rounded="xl">
      <DialogHeader
        @close="close"
        :header="t('scene_scraper.auto_scrape_multiple')"
        icon="movie-search-outline"
        :buttons="headerButtons"
        closable
      />

      <v-progress-linear
        :model-value="progress"
        color="primary"
        class="mb-0"
      />

      <SceneReviewPanel
        v-if="reviewMode && sceneScraperStore.reviewQueue.length"
        @back="reviewMode = false"
      />

      <template v-else>
      <BulkScrapeProcessStatus v-model="statusFilter" :counts="statusCounts" />

      <v-card-text class="pa-0">
        <v-virtual-scroll
          v-if="visibleItems.length"
          :height="listHeight"
          :items="visibleItems"
          :item-height="ITEM_HEIGHT"
          class="virtual-scroller bulk-scrape-results"
        >
          <template #default="{ item }">
            <v-list-item class="bulk-scrape-results__item">
              <template #prepend>
                <SceneMediaThumb :media-id="item.media.id" class="mr-4">
                  <span class="bulk-scrape-results__badge">
                    <v-icon
                      size="14"
                      :color="statusColor(item.status)"
                      :class="{'bulk-scrape-results__spin': item.status === 'searching'}"
                    >
                      {{ statusIcon(item.status) }}
                    </v-icon>
                  </span>
                </SceneMediaThumb>
              </template>

              <v-list-item-title class="font-weight-medium">
                {{ item.media.name || `#${item.media.id}` }}
              </v-list-item-title>
              <v-list-item-subtitle :class="statusTextClass(item.status)">
                <span v-if="item.status === 'searching'">{{ t('scraper.status.searching') }}</span>
                <span v-else-if="item.status === 'done'">
                  {{ t('scraper.status.matched', { name: item.sceneTitle || '' }) }}
                </span>
                <span v-else-if="item.status === 'review'">{{ t('scraper.status.review') }}</span>
                <span v-else-if="item.status === 'not_found'">{{ t('scraper.status.not_found') }}</span>
                <span v-else-if="item.error === 'cancelled'">{{ t('scraper.status.cancelled') }}</span>
                <span v-else-if="item.status === 'error'">{{ errorLabel(item) }}</span>
                <span v-else>{{ t('scraper.status.pending') }}</span>
              </v-list-item-subtitle>
            </v-list-item>
          </template>
        </v-virtual-scroll>
      </v-card-text>
      </template>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, onMounted, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDialogsStore} from '@/stores/dialogs'
import {useSceneScraperStore} from '../stores/sceneScraper'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import BulkScrapeProcessStatus from './scraper/BulkScrapeProcessStatus.vue'
import SceneReviewPanel from './scraper/SceneReviewPanel.vue'
import SceneMediaThumb from './scraper/SceneMediaThumb.vue'
import {countBulkScrapeStatuses} from '../utils/bulkScrapeStatusCounts'
import {
  bulkScrapeFilterCount,
  filterBulkScrapeItems,
  type BulkScrapeStatusFilter,
} from '../utils/bulkScrapeStatusFilter'
import type { SceneScraperBatchItem } from '../types/sceneScraper'

const {t, te} = useI18n()
const dialogsStore = useDialogsStore()
const sceneScraperStore = useSceneScraperStore()
const dialog = ref(false)
const reviewMode = ref(false)
const statusFilter = ref<BulkScrapeStatusFilter>('all')

// Leave review mode as soon as nothing is left, so a later batch does not open it by itself.
watch(() => sceneScraperStore.reviewQueue.length, (length) => {
  if (!length) reviewMode.value = false
})

const items = computed(() =>
  dialogsStore.sceneScraperMultiple.items as SceneScraperBatchItem[],
)
const progress = computed(() => dialogsStore.sceneScraperMultiple.progress)

const statusCounts = computed(() => countBulkScrapeStatuses(items.value))

const visibleItems = computed(() => filterBulkScrapeItems(items.value, statusFilter.value))

watch(statusCounts, (counts) => {
  if (statusFilter.value !== 'all' && bulkScrapeFilterCount(counts, statusFilter.value) === 0) {
    statusFilter.value = 'all'
  }
})

const ITEM_HEIGHT = 72
const MAX_LIST_HEIGHT = 420

const listHeight = computed(() => {
  const count = visibleItems.value.length
  if (!count) return 0
  return Math.min(count * ITEM_HEIGHT, MAX_LIST_HEIGHT)
})

const headerButtons = computed(() => {
  if (sceneScraperStore.autoScrapeInProgress) {
    return [{
      icon: 'stop',
      text: t('common.stop'),
      color: 'error',
      outlined: false,
      action: () => sceneScraperStore.cancelAutoScrape(),
    }]
  }
  if (sceneScraperStore.reviewQueue.length && !reviewMode.value) {
    return [{
      icon: 'eye-check-outline',
      text: t('scene_scraper.review.start', {count: sceneScraperStore.reviewQueue.length}),
      color: 'primary',
      outlined: false,
      action: () => { reviewMode.value = true },
    }]
  }
  return []
})

function statusColor(status?: SceneScraperBatchItem['status']) {
  if (status === 'done') return 'success'
  if (status === 'searching') return 'primary'
  if (status === 'not_found') return 'warning'
  if (status === 'review') return 'primary'
  if (status === 'error') return 'error'
  return undefined
}

function statusIcon(status?: SceneScraperBatchItem['status']) {
  if (status === 'done') return 'mdi-check-circle'
  if (status === 'searching') return 'mdi-loading'
  if (status === 'not_found') return 'mdi-help-circle'
  if (status === 'review') return 'mdi-eye-check-outline'
  if (status === 'error') return 'mdi-alert-circle'
  return 'mdi-clock-outline'
}

function statusTextClass(status?: SceneScraperBatchItem['status']) {
  if (status === 'done') return 'text-success'
  if (status === 'review') return 'text-primary'
  if (status === 'not_found') return 'text-warning'
  if (status === 'error') return 'text-error'
  return undefined
}

function errorLabel(item: SceneScraperBatchItem): string {
  const code = String(item.error || '').trim()
  const detail = String(item.errorDetail || '').trim()
  if (code) {
    const key = `scene_scraper.auto_scrape_error.${code}`
    if (te(key)) {
      const label = t(key)
      if (detail && detail !== label) return `${label}: ${detail}`
      return label
    }
  }
  if (detail) return detail
  return t('scraper.status.error')
}

function hide() {
  dialogsStore.sceneScraperMultiple.show = false
}

function close() {
  if (sceneScraperStore.autoScrapeInProgress) {
    hide()
    return
  }
  dialog.value = false
  dialogsStore.sceneScraperMultiple.show = false
  sceneScraperStore.clearBatchTask()
}

onMounted(() => {
  dialog.value = dialogsStore.sceneScraperMultiple.show
})
</script>

<style scoped>
.bulk-scrape-results__item {
  min-height: 72px;
  padding-inline: 16px;
}

.bulk-scrape-results__badge {
  position: absolute;
  right: 4px;
  bottom: 4px;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  background: rgba(var(--v-theme-surface), 0.92);
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.3);
}

.bulk-scrape-results__spin {
  animation: bulk-scrape-spin 1s linear infinite;
}

@keyframes bulk-scrape-spin {
  to { transform: rotate(360deg); }
}
</style>
