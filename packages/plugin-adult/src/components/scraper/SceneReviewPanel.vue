<template>
  <div v-if="entry" class="scene-review">
    <div class="scene-review__head">
      <div class="scene-review__file">
        <div class="text-subtitle-1 text-truncate">{{ entry.media.name || entry.media.basename }}</div>
        <div class="text-caption text-medium-emphasis text-truncate">
          {{ entry.media.basename }} · {{ formatReviewDuration(entry.media.duration) }}
        </div>
      </div>
      <v-chip size="small" variant="tonal">
        {{ t('scene_scraper.review.progress', {current: current, total: total}) }}
      </v-chip>
    </div>

    <div class="scene-review__compare">
      <figure class="scene-review__side">
        <SceneMediaThumb :media-id="entry.media.id" :width="260" :height="146"/>
        <figcaption>{{ t('scene_scraper.review.your_file') }}</figcaption>
      </figure>
      <v-icon class="scene-review__vs" size="28">mdi-arrow-left-right</v-icon>
      <figure class="scene-review__side">
        <img
          v-if="selectedPoster"
          :src="selectedPoster"
          class="scene-review__big-poster"
          referrerpolicy="no-referrer"
          alt=""
        >
        <div v-else class="scene-review__big-poster scene-review__big-poster--empty">
          <v-icon size="28">mdi-image-off-outline</v-icon>
        </div>
        <figcaption>{{ t('scene_scraper.review.scene') }}</figcaption>
      </figure>
    </div>

    <v-list class="scene-review__list" lines="three" density="comfortable">
      <v-list-item
        v-for="(candidate, index) in candidates"
        :key="candidate.scene.id"
        :active="index === selected"
        rounded="lg"
        class="scene-review__candidate"
        @click="selected = index"
        @dblclick="accept"
      >
        <template #prepend>
          <div class="scene-review__key">{{ index + 1 }}</div>
          <img
            v-if="posterUrl(candidate)"
            :src="posterUrl(candidate)"
            class="scene-review__poster"
            loading="lazy"
            referrerpolicy="no-referrer"
            alt=""
          >
          <div v-else class="scene-review__poster scene-review__poster--empty" />
        </template>

        <v-list-item-title class="text-wrap">{{ candidate.scene.title }}</v-list-item-title>
        <v-list-item-subtitle>
          {{ candidateMeta(candidate) }}
        </v-list-item-subtitle>

        <template #append>
          <v-chip
            v-if="candidate.score != null"
            size="small"
            variant="tonal"
            :color="candidate.confidence === 'high' ? 'success' : 'warning'"
          >
            {{ t('scene_scraper.review.match', {percent: Math.round(candidate.score * 100)}) }}
          </v-chip>
        </template>
      </v-list-item>
    </v-list>

    <div class="scene-review__actions">
      <span class="text-caption text-medium-emphasis">{{ t('scene_scraper.review.hotkeys') }}</span>
      <v-spacer />
      <v-btn variant="text" rounded :disabled="busy" @click="emit('back')">
        {{ t('scene_scraper.review.back') }}
      </v-btn>
      <v-btn variant="tonal" rounded :disabled="busy" @click="skip">
        {{ t('scene_scraper.review.skip') }}
      </v-btn>
      <v-btn color="primary" variant="flat" rounded :loading="busy" @click="accept">
        {{ t('scene_scraper.review.accept') }}
      </v-btn>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useNotificationsStore} from '@/stores/notifications'
import {useItemsListSync} from '@/composable/itemsListSync'
import {formatReviewDuration} from '@/utils/reviewModeTrailers'
import {useSceneScraperStore} from '../../stores/sceneScraper'
import {applySceneScrapeResultToCard} from '../../services/sceneScraperCardRefresh'
import {pickBestSceneImage} from '../../utils/sceneScraperPoster'
import type {SceneReviewCandidate} from '../../utils/sceneAutoApplyDecision'
import SceneMediaThumb from './SceneMediaThumb.vue'

const MAX_CANDIDATES = 3

const emit = defineEmits<{ back: [] }>()

const {t} = useI18n()
const store = useSceneScraperStore()
const notificationsStore = useNotificationsStore()
const listSync = useItemsListSync()

const selected = ref(0)
const busy = ref(false)
// Queue length when the panel opened, so "3 of 12" stays stable while entries leave the queue.
const total = ref(store.reviewQueue.length)

const entry = computed(() => store.reviewQueue[0] ?? null)
const candidates = computed(() => (entry.value?.candidates ?? []).slice(0, MAX_CANDIDATES))
const current = computed(() => Math.min(total.value, total.value - store.reviewQueue.length + 1))

const selectedPoster = computed(() => {
  const candidate = candidates.value[selected.value]
  return candidate ? posterUrl(candidate) : ''
})

watch(() => entry.value?.media.id, () => {
  selected.value = 0
})

function posterUrl(candidate: SceneReviewCandidate): string {
  return pickBestSceneImage(candidate.scene.images)?.url ?? ''
}

function candidateMeta(candidate: SceneReviewCandidate): string {
  const {scene} = candidate
  const parts = [
    scene.studio?.name,
    String(scene.release_date || scene.date || '').slice(0, 10),
    scene.duration ? formatReviewDuration(scene.duration) : '',
  ]
  return parts.filter(Boolean).join(' · ')
}

async function accept() {
  const media = entry.value?.media
  const candidate = candidates.value[selected.value]
  if (!media || !candidate || busy.value) return

  busy.value = true
  try {
    const result = await store.applyReviewCandidate({
      mediaId: Number(media.id),
      sceneId: candidate.scene.id,
    })
    if (result.success) {
      await applySceneScrapeResultToCard(result.mediaId, result, {refreshThumb: true})
      listSync.getItemsFromDb({ids: [result.mediaId], type: 'media'})
    } else {
      notificationsStore.setNotification({
        type: 'warning',
        title: t('scene_scraper.review.failed'),
        text: candidate.scene.title || '',
      })
    }
  } finally {
    busy.value = false
  }
}

function skip() {
  const media = entry.value?.media
  if (!media || busy.value) return
  store.skipReview(Number(media.id))
}

function onKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (target && (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName))) return
  if (event.ctrlKey || event.metaKey || event.altKey || busy.value) return

  const count = candidates.value.length
  if (event.key >= '1' && event.key <= String(MAX_CANDIDATES)) {
    const index = Number(event.key) - 1
    if (index < count) selected.value = index
  } else if (event.key === 'ArrowDown') {
    selected.value = Math.min(selected.value + 1, count - 1)
  } else if (event.key === 'ArrowUp') {
    selected.value = Math.max(selected.value - 1, 0)
  } else if (event.key === 'Enter') {
    void accept()
  } else if (event.key === 's' || event.key === 'S' || event.key === 'ArrowRight') {
    skip()
  } else {
    return
  }
  event.preventDefault()
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<style scoped>
.scene-review {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 16px 16px;
}

.scene-review__head {
  display: flex;
  align-items: center;
  gap: 12px;
}

.scene-review__file {
  min-width: 0;
  flex: 1;
}

.scene-review__compare {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 16px;
  padding: 8px 0 12px;
}

.scene-review__side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  margin: 0;
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.scene-review__big-poster {
  display: block;
  width: 260px;
  height: 146px;
  border-radius: 8px;
  object-fit: cover;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.scene-review__big-poster--empty {
  display: flex;
  align-items: center;
  justify-content: center;
  opacity: 0.6;
}

.scene-review__vs {
  opacity: 0.55;
}

.scene-review__list {
  background: transparent;
  padding: 0;
}

.scene-review__candidate {
  margin-bottom: 6px;
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
}

.scene-review__key {
  width: 22px;
  margin-right: 8px;
  text-align: center;
  font-size: 12px;
  opacity: 0.6;
}

.scene-review__poster {
  width: 96px;
  height: 54px;
  margin-right: 16px;
  border-radius: 8px;
  object-fit: cover;
}

.scene-review__poster--empty {
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.scene-review__actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>
