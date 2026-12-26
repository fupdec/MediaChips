<template>
  <v-dialog
    :model-value="review.active"
    fullscreen
    transition="fade-transition"
    content-class="review-mode-dialog"
    no-click-animation
    @update:model-value="onDialogToggle"
  >
    <div
      v-if="review.active"
      ref="rootRef"
      class="review-mode"
      tabindex="-1"
      @keydown="onKeydown"
    >
      <div
        class="review-mode__chrome"
        :class="{
          'review-mode__chrome--traffic-lights': trafficLightsVisible,
          'review-mode__chrome--win-caption': winCaptionVisible,
        }"
      >
        <div class="review-mode__title">
          <div class="review-mode__name" :title="current?.name || ''">
            {{ current?.name || t('review_mode.untitled') }}
          </div>
          <div class="review-mode__chrome-meta text-caption">
            <span class="review-mode__counter">{{ review.counter }}</span>
            <span
              v-if="durationLabel"
              class="review-mode__duration"
            >{{ durationLabel }}</span>
          </div>
          <div
            v-if="review.fromInbox"
            class="review-mode__inbox-pill text-caption"
          >
            {{ t('review_mode.from_inbox') }}
          </div>
        </div>
        <v-spacer/>
        <div class="review-mode__chrome-actions">
          <v-btn
            :aria-label="t('review_mode.play')"
            icon
            variant="text"
            color="white"
            size="small"
            @click="playCurrent"
          >
            <v-icon>mdi-play</v-icon>
            <v-tooltip activator="parent" location="bottom">
              {{ t('review_mode.play') }}
            </v-tooltip>
          </v-btn>
          <v-btn
            :aria-label="t('review_mode.edit')"
            icon
            variant="text"
            color="white"
            size="small"
            @click="editCurrent"
          >
            <v-icon>mdi-pencil</v-icon>
            <v-tooltip activator="parent" location="bottom">
              {{ t('review_mode.edit') }}
            </v-tooltip>
          </v-btn>
          <v-btn
            :aria-label="t('common.close')"
            icon
            variant="text"
            color="white"
            size="small"
            @click="close"
          >
            <v-icon>mdi-close</v-icon>
            <v-tooltip activator="parent" location="bottom">
              {{ t('common.close') }}
            </v-tooltip>
          </v-btn>
        </div>
      </div>

      <div class="review-mode__stage">
        <div class="review-mode__nav-wrap">
          <v-progress-circular
            v-if="prevGridWarming"
            class="review-mode__nav-progress"
            indeterminate
            size="56"
            width="3"
            color="primary"
          />
          <v-btn
            :aria-label="t('common.previous')"
            class="review-mode__nav review-mode__nav--prev"
            icon
            variant="tonal"
            color="white"
            :disabled="!review.hasPrev"
            @click="goPrev"
          >
            <v-icon size="32">mdi-chevron-left</v-icon>
          </v-btn>
        </div>

        <div class="review-mode__card">
          <div class="review-mode__media">
            <ReviewModeMediaStage
              :media="current"
              :media-path="appStore.mediaPath"
              :media-type="currentMediaType"
              @play-full="playCurrent"
            />
            <div
              v-if="review.statusText"
              class="review-mode__status"
            >
              {{ review.statusText }}
            </div>
          </div>

          <ReviewModeFacesStrip
            :media-id="review.currentId"
            :db-path="appStore.dbPath"
            @open="openFaces"
          />

          <div class="review-mode__meta">
            <div class="review-mode__controls">
              <v-rating
                class="review-mode__rating"
                :model-value="Number(current?.rating) || 0"
                active-color="#ffc107"
                color="rgba(255,255,255,0.28)"
                density="compact"
                hover
                clearable
                @update:model-value="setRating"
              />
              <button
                type="button"
                class="review-mode__fav"
                :class="{'review-mode__fav--on': Boolean(current?.favorite)}"
                :title="t('review_mode.favorite_hint')"
                :aria-pressed="Boolean(current?.favorite)"
                @click="toggleFavorite"
              >
                <v-icon size="18">
                  {{ current?.favorite ? 'mdi-heart' : 'mdi-heart-outline' }}
                </v-icon>
              </button>
            </div>

            <div
              v-if="assignedTags.length"
              class="review-mode__assigned"
            >
              <v-chip
                v-for="tag in assignedTags"
                :key="`${tag.metaId}:${tag.tagId}`"
                size="small"
                rounded="pill"
                density="comfortable"
                :variant="tag.visual.variant"
                :color="tag.visual.color"
                :style="tag.visual.style"
                :class="tag.visual.className"
              >
                {{ tag.name }}
              </v-chip>
            </div>
          </div>
        </div>

        <div class="review-mode__nav-wrap">
          <v-progress-circular
            v-if="nextGridWarming"
            class="review-mode__nav-progress"
            indeterminate
            size="56"
            width="3"
            color="primary"
          />
          <v-btn
            :aria-label="t('common.next')"
            class="review-mode__nav review-mode__nav--next"
            icon
            variant="tonal"
            color="white"
            :disabled="!review.hasNext"
            @click="goNext"
          >
            <v-icon size="32">mdi-chevron-right</v-icon>
          </v-btn>
        </div>
      </div>

      <div class="review-mode__dock">
        <!-- With a keyboard this is the D key. -->
        <div v-if="review.fromInbox" class="review-mode__inbox-done hint-touch">
          <v-btn
            color="primary"
            variant="flat"
            rounded="pill"
            prepend-icon="mdi-check"
            @click="markInboxDoneAndNext"
          >
            {{ t('review_mode.inbox_done_next') }}
          </v-btn>
        </div>
        <div class="review-mode__hints hint-touch">
          <span><v-icon size="16" icon="mdi-star-outline"/> {{ t('review_mode.hint_rating_touch') }}</span>
          <span><v-icon size="16" icon="mdi-heart-outline"/> {{ t('review_mode.hint_favorite') }}</span>
          <span><v-icon size="16" icon="mdi-play"/> {{ t('review_mode.hint_play') }}</span>
          <span v-if="isVideoCurrent">{{ t('review_mode.hint_tile_clip_touch') }}</span>
        </div>
        <div class="review-mode__hints hint-pointer">
          <span><kbd>←</kbd>/<kbd>→</kbd> {{ t('review_mode.hint_nav') }}</span>
          <span><kbd>1</kbd>–<kbd>5</kbd> {{ t('review_mode.hint_rating') }}</span>
          <span><kbd>F</kbd> {{ t('review_mode.hint_favorite') }}</span>
          <span><kbd>Space</kbd> {{ t('review_mode.hint_play') }}</span>
          <span v-if="isVideoCurrent">{{ t('review_mode.hint_tile_clip') }}</span>
          <span v-if="review.fromInbox"><kbd>D</kbd> {{ t('review_mode.hint_inbox_done') }}</span>
          <span><kbd>Esc</kbd> {{ t('common.close') }}</span>
        </div>

        <div class="review-mode__tags-toolbar">
          <div class="review-mode__tags-source" aria-live="polite">
            <v-progress-circular
              v-if="showSimilarTagsLoading"
              indeterminate
              size="14"
              width="2"
              class="review-mode__tags-spinner"
            />
            <span class="review-mode__tags-source-label">
              {{ showSimilarTagsLoading ? t('review_mode.tags_loading') : tagsSourceLabel }}
            </span>
          </div>
          <div class="review-mode__tags-mode" role="group" :aria-label="t('review_mode.tags_mode')">
            <button
              type="button"
              class="review-mode__tags-mode-btn"
              :class="{'review-mode__tags-mode-btn--on': tagMode === 'similar'}"
              @click="setTagMode('similar')"
            >
              {{ t('review_mode.tags_similar') }}
            </button>
            <button
              type="button"
              class="review-mode__tags-mode-btn"
              :class="{'review-mode__tags-mode-btn--on': tagMode === 'top'}"
              @click="setTagMode('top')"
            >
              {{ t('review_mode.tags_top') }}
            </button>
          </div>
        </div>

        <div
          class="review-mode__tags"
          :aria-busy="showSimilarTagsLoading ? 'true' : 'false'"
        >
          <button
            v-for="entry in dockTagEntries"
            :key="`${entry.slot.source || 'tag'}:${entry.slot.tagId}`"
            type="button"
            class="review-mode__tag"
            :class="entry.visual.className"
            :style="entry.visual.style"
            :title="slotSourceTitle(entry.slot)"
            @click="toggleTag(entry.slot)"
          >
            <kbd class="hint-pointer">{{ entry.slot.label }}</kbd>
            <v-icon
              v-if="entry.slot.source === 'focus'"
              icon="mdi-target"
              size="12"
              class="review-mode__tag-focus-icon"
              aria-hidden="true"
            />
            <span>{{ entry.slot.name }}</span>
          </button>
          <div
            v-if="!dockTagEntries.length"
            class="review-mode__tags-empty text-medium-emphasis"
          >
            {{ showSimilarTagsLoading ? t('review_mode.tags_loading') : tagsEmptyLabel }}
          </div>
        </div>
      </div>
    </div>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {storeToRefs} from 'pinia'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {usePlayerStore} from '@/stores/player'
import {useReviewModeStore, type ReviewTagSlot} from '@/stores/reviewMode'
import {useSessionFocusStore} from '@/stores/sessionFocus'
import {useSettingsStore} from '@/stores/settings'
import {useItemsListSync} from '@/composable/itemsListSync'
import {useWindowChromeInsets} from '@/composable/useWindowChromeInsets'
import {findMediaTypeById, isVideoMediaType} from '@/utils/mediaType'
import {
  composeReviewTagSlots,
  favoriteTagCandidates,
  findReviewTagSlot,
  suggestionsToCandidates,
  type ReviewTagCandidate,
} from '@/utils/reviewModeTags'
import {buildReviewAssignedChipVisual, buildReviewDockTagVisual} from '@/utils/reviewModeTagVisual'
import {resolveReviewHotkey} from '@/utils/reviewModeHotkeys'
import {completeInboxPendingIfNeeded} from '@/utils/reviewInboxHandoff'
import {isTypingTarget} from '@/utils/keyboardTarget'
import {formatReviewDuration} from '@/utils/reviewModeTrailers'
import {
  clearReviewGridPrefetch,
  isReviewGridWarmupPending,
  reviewGridStatusVersion,
  scheduleReviewGridPrefetch,
} from '@/utils/reviewModeGridPrefetch'
import type {MediaItem} from '@/types/stores'
import ReviewModeMediaStage from '@/components/app/ReviewModeMediaStage.vue'
import ReviewModeFacesStrip from '@/components/app/ReviewModeFacesStrip.vue'

const {t} = useI18n()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const dialogsStore = useDialogsStore()
const playerStore = usePlayerStore()
const review = useReviewModeStore()
const sessionFocus = useSessionFocusStore()
const settingsStore = useSettingsStore()
const listSync = useItemsListSync()
const {trafficLightsVisible, winCaptionVisible} = useWindowChromeInsets()
const {active} = storeToRefs(review)

const rootRef = ref<HTMLElement | null>(null)
type ReviewTagMode = 'similar' | 'top'
const tagMode = ref<ReviewTagMode>('similar')
const tagsLoading = ref(false)
const similarCandidates = ref<ReviewTagCandidate[]>([])
const similarCandidatesCache = new Map<number, ReviewTagCandidate[]>()
const muteAssignedTagColors = computed(() => settingsStore.mute_card_tag_colors !== '0')

const current = computed(() => review.current)

const currentMediaType = computed(() => findMediaTypeById(
  appStore.mediaTypes,
  current.value?.mediaTypeId ?? itemsStore.environment?.media_type_id,
))

const isVideoCurrent = computed(() => isVideoMediaType(currentMediaType.value))

const prevMediaId = computed(() => {
  if (!review.hasPrev) return null
  return review.mediaIds[review.index - 1] ?? null
})

const nextMediaId = computed(() => {
  if (!review.hasNext) return null
  return review.mediaIds[review.index + 1] ?? null
})

const prevGridWarming = computed(() => {
  void reviewGridStatusVersion.value
  return isReviewGridWarmupPending(prevMediaId.value)
})

const nextGridWarming = computed(() => {
  void reviewGridStatusVersion.value
  return isReviewGridWarmupPending(nextMediaId.value)
})

const durationLabel = computed(() => {
  const duration = Number(current.value?.duration)
  if (!Number.isFinite(duration) || duration <= 0) return ''
  return formatReviewDuration(duration)
})

function suggestionColorByTagId(): Map<number, string | null | undefined> {
  const map = new Map<number, string | null | undefined>()
  for (const tag of appStore.tags || []) {
    const id = Number(tag.id)
    if (Number.isFinite(id) && id > 0) map.set(id, tag.color ?? null)
  }
  return map
}

function focusCandidates(): ReviewTagCandidate[] {
  return sessionFocus.tags.map((tag) => ({
    tagId: tag.tagId,
    metaId: tag.metaId,
    name: tag.name,
    color: tag.color ?? null,
    source: 'focus' as const,
  }))
}

function topCandidates(): ReviewTagCandidate[] {
  return favoriteTagCandidates(appStore.tags)
}

const tagSlots = computed(() => composeReviewTagSlots({
  focus: focusCandidates(),
  fill: tagMode.value === 'similar' ? similarCandidates.value : topCandidates(),
}))

const showSimilarTagsLoading = computed(() => (
  tagsLoading.value && tagMode.value === 'similar'
))

const tagsSourceLabel = computed(() => {
  if (tagMode.value === 'top') return t('review_mode.tags_from_top')
  return t('review_mode.tags_from_similar')
})

const tagsEmptyLabel = computed(() => {
  if (tagMode.value === 'top') return t('review_mode.no_top_tags')
  return t('review_mode.no_similar_tags')
})

function slotSourceTitle(slot: ReviewTagSlot): string {
  if (slot.source === 'focus') return t('review_mode.tags_from_focus')
  if (slot.source === 'top') return t('review_mode.tags_from_top')
  return t('review_mode.tags_from_similar')
}

function setTagMode(mode: ReviewTagMode) {
  if (tagMode.value === mode) return
  tagMode.value = mode
}

async function loadSimilarCandidates(mediaId: number): Promise<ReviewTagCandidate[]> {
  const colorByTagId = suggestionColorByTagId()
  try {
    const clip = await typedApi.suggestTagsFromSimilar({
      seedId: mediaId,
      method: 'clip',
      apply: false,
      tagLimit: 9,
    })
    const clipCandidates = suggestionsToCandidates(clip.data?.suggestions, {
      colorByTagId,
      source: 'similar',
    })
    if (clipCandidates.length) return clipCandidates
  } catch {
    // CLIP / Pro / model missing — fall through to visual neighbors.
  }

  try {
    const visual = await typedApi.suggestTagsFromSimilar({
      seedId: mediaId,
      method: 'visual',
      apply: false,
      tagLimit: 9,
    })
    return suggestionsToCandidates(visual.data?.suggestions, {
      colorByTagId,
      source: 'similar',
    })
  } catch {
    // Optional hints must never interrupt review.
    return []
  }
}

const assignedTags = computed(() => {
  const tags = current.value?.tags || []
  return tags
    .map((entry) => {
      const tagId = Number(entry.tagId)
      const metaId = Number(entry.metaId)
      const tag = appStore.getTagById(tagId)
      const name = tag?.name ? String(tag.name) : ''
      if (!name || !Number.isFinite(tagId) || tagId <= 0) return null
      const resolvedMetaId = Number.isFinite(metaId) && metaId > 0
        ? metaId
        : Number(tag?.metaId) || 0
      const meta = appStore.getMetaById(resolvedMetaId)
      return {
        tagId,
        metaId: resolvedMetaId,
        name,
        visual: buildReviewAssignedChipVisual({
          tagColor: tag?.color,
          metaColorEnabled: meta?.color,
          chipVariant: meta?.chipVariant,
        }, {muted: muteAssignedTagColors.value}),
      }
    })
    .filter(Boolean) as Array<{
      tagId: number
      metaId: number
      name: string
      visual: ReturnType<typeof buildReviewAssignedChipVisual>
    }>
})

function isTagAssigned(tagId: number): boolean {
  return Boolean(current.value?.tags?.some((entry) => Number(entry.tagId) === Number(tagId)))
}

function dockTagVisual(slot: ReviewTagSlot) {
  const tag = appStore.getTagById(slot.tagId)
  const meta = appStore.getMetaById(slot.metaId)
  return buildReviewDockTagVisual({
    tagColor: tag?.color ?? slot.color,
    metaColorEnabled: meta?.color,
    chipVariant: meta?.chipVariant,
  }, {
    assigned: isTagAssigned(slot.tagId),
    focus: slot.source === 'focus',
  })
}

const dockTagEntries = computed(() => tagSlots.value.map((slot) => ({
  slot,
  visual: dockTagVisual(slot),
})))

function focusRoot() {
  nextTick(() => rootRef.value?.focus())
}

function onDialogToggle(value: boolean) {
  if (!value) close()
}

function close() {
  if (review.fromInbox) {
    completeInboxPendingIfNeeded(review.currentId)
  }
  clearReviewGridPrefetch()
  review.close()
}

function goPrev() {
  review.goPrev()
}

function goNext() {
  const leavingId = review.currentId
  const moved = review.goNext()
  if (review.fromInbox) {
    // Mark the item we left (or the last item when already at the end).
    const doneId = moved ? leavingId : review.currentId
    if (completeInboxPendingIfNeeded(doneId)) {
      review.showStatus(t('review_mode.status_inbox_done'))
    }
  }
}

async function setRating(value: string | number | null | undefined) {
  const item = current.value
  if (!item) return
  const numeric = value == null || value === '' ? null : Number(value)
  let rating = numeric == null || Number.isNaN(numeric) || numeric === 0 ? null : numeric
  // Same digit again clears the rating (3 → 3 → 0).
  if (rating != null && Number(item.rating) === rating) {
    rating = null
  }
  try {
    await typedApi.updateEntity('media', item.id, {rating: rating ?? undefined})
    review.patchCurrent({rating})
    itemsStore.updateItemField({id: item.id, field: 'rating', value: rating})
    review.showStatus(
      rating == null
        ? t('review_mode.status_rating_cleared')
        : t('review_mode.status_rating', {rating}),
    )
  } catch (error) {
    console.error(error)
  }
}

async function toggleFavorite() {
  const item = current.value
  if (!item) return
  const next = item.favorite ? 0 : 1
  try {
    await typedApi.updateEntity('media', item.id, {favorite: next})
    review.patchCurrent({favorite: Boolean(next)})
    itemsStore.updateItemField({id: item.id, field: 'favorite', value: next})
    review.showStatus(
      next
        ? t('review_mode.status_favorite_on')
        : t('review_mode.status_favorite_off'),
    )
  } catch (error) {
    console.error(error)
  }
}

async function toggleTag(slot: ReviewTagSlot) {
  const item = current.value
  if (!item) return
  const assigned = isTagAssigned(slot.tagId)
  try {
    if (assigned) {
      await typedApi.removeTagFromItem('media', {
        mediaId: item.id,
        tagId: slot.tagId,
      })
      itemsStore.removeTagFromItem({itemId: item.id, tagId: slot.tagId})
      const nextTags = (item.tags || []).filter((entry) => Number(entry.tagId) !== slot.tagId)
      review.patchCurrent({tags: nextTags})
      review.showStatus(t('review_mode.status_tag_removed', {name: slot.name}))
    } else {
      await typedApi.createTagsInMediaOne({
        mediaId: item.id,
        tagId: slot.tagId,
        metaId: slot.metaId,
      })
      const nextTags = [...(item.tags || []), {tagId: slot.tagId, metaId: slot.metaId}]
      review.patchCurrent({tags: nextTags})
      review.showStatus(t('review_mode.status_tag_added', {name: slot.name}))
    }
    listSync.getItemsFromDb({ids: [item.id], type: 'media'})
  } catch (error) {
    console.error(error)
  }
}

function playCurrent() {
  const item = current.value
  if (!item) return
  const playlist = review.mediaIds
    .map((id) => review.mediaById[id])
    .filter(Boolean) as MediaItem[]
  void itemsStore.playVideo({video: item, videos: playlist})
}

function editCurrent() {
  const item = current.value
  if (!item) return
  dialogsStore.editMedia(item, currentMediaType.value ?? null)
}

function openFaces() {
  const item = current.value
  if (!item) return
  dialogsStore.openFaceResults(item)
}

function markInboxDoneAndNext() {
  if (!review.fromInbox) return
  const id = review.currentId
  if (completeInboxPendingIfNeeded(id)) {
    review.showStatus(t('review_mode.status_inbox_done'))
  }
  if (!review.goNext()) {
    // Last item — leave review after marking done.
    review.close()
  }
}

async function onKeydown(event: KeyboardEvent) {
  if (!review.active) return
  if (playerStore.active) return
  if (isTypingTarget(event.target)) return
  if (dialogsStore.mediaEditing.show) return

  const action = resolveReviewHotkey(event, {fromInbox: review.fromInbox})
  if (!action) return

  event.preventDefault()
  event.stopPropagation()

  switch (action.type) {
    case 'close':
      close()
      break
    case 'prev':
      goPrev()
      break
    case 'next':
      goNext()
      break
    case 'inboxDone':
      markInboxDoneAndNext()
      break
    case 'rating':
      await setRating(action.value)
      break
    case 'favorite':
      await toggleFavorite()
      break
    case 'play':
      playCurrent()
      break
    case 'edit':
      editCurrent()
      break
    case 'tag': {
      const slot = findReviewTagSlot(tagSlots.value, action.code)
      if (slot) await toggleTag(slot)
      break
    }
  }
}

function onWindowKeydown(event: KeyboardEvent) {
  void onKeydown(event)
}

function clearSimilarTagCache() {
  similarCandidatesCache.clear()
  similarCandidates.value = []
  tagsLoading.value = false
}

watch(active, (isActive) => {
  if (isActive) {
    window.addEventListener('keydown', onWindowKeydown, true)
    focusRoot()
  } else {
    window.removeEventListener('keydown', onWindowKeydown, true)
    clearReviewGridPrefetch()
    clearSimilarTagCache()
  }
})

watch(
  () => [review.active, review.index, review.currentId, appStore.mediaPath] as const,
  () => {
    if (!review.active || !appStore.mediaPath) return
    scheduleReviewGridPrefetch({
      mediaPath: appStore.mediaPath,
      mediaIds: review.mediaIds,
      index: review.index,
    })
  },
)

watch(
  () => [review.active, review.currentId, appStore.dbPath, appStore.localhost] as const,
  async ([isActive, mediaId], _, onCleanup) => {
    let stale = false
    onCleanup(() => { stale = true })
    if (!isActive || !mediaId) {
      similarCandidates.value = []
      tagsLoading.value = false
      return
    }
    const cached = similarCandidatesCache.get(mediaId)
    if (cached) {
      similarCandidates.value = cached
      tagsLoading.value = false
      return
    }
    tagsLoading.value = true
    const next = await loadSimilarCandidates(mediaId)
    if (stale) return
    similarCandidatesCache.set(mediaId, next)
    similarCandidates.value = next
    tagsLoading.value = false
  },
  {immediate: true},
)

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onWindowKeydown, true)
  clearReviewGridPrefetch()
})
</script>

<style scoped>
.review-mode {
  outline: none;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: radial-gradient(120% 80% at 50% 0%, #2a2a32 0%, #121218 55%, #0a0a0e 100%);
  color: #fff;
}

.review-mode__chrome {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 16px;
  background: rgba(0, 0, 0, 0.35);
  backdrop-filter: blur(8px);
}

/* Native traffic lights sit over the page (electron/mainWindow.ts): keep the title clear of them. */
.review-mode__chrome--traffic-lights {
  padding-inline-start: calc(var(--mac-traffic-lights-width, 78px) + 16px);
  -webkit-app-region: drag;
}

.review-mode__chrome--traffic-lights .review-mode__chrome-actions {
  -webkit-app-region: no-drag;
}

/* Windows caption buttons (3×46px + drag strip) stay fixed top-right over the dialog. */
.review-mode__chrome--win-caption {
  padding-inline-end: 170px;
}

.review-mode__title {
  min-width: 0;
}

.review-mode__name {
  font-size: 1.05rem;
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: min(70vw, 720px);
}

.review-mode__chrome-meta {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin-top: 2px;
  opacity: 0.72;
}

.review-mode__counter,
.review-mode__duration {
  font-size: 0.8rem;
}

.review-mode__duration::before {
  content: '·';
  margin-right: 8px;
  opacity: 0.55;
}

.review-mode__inbox-pill {
  display: inline-flex;
  margin-top: 2px;
  padding: 2px 8px;
  border-radius: 999px;
  background: rgba(var(--v-theme-primary), 0.35);
  opacity: 0.95;
}

.review-mode__chrome-actions {
  display: flex;
  gap: 4px;
}

.review-mode__stage {
  flex: 1;
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: stretch;
  justify-items: center;
  gap: 12px;
  padding: 12px 16px;
  min-height: 0;
}

.review-mode__card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  max-width: 1100px;
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: auto;
  align-self: stretch;
  justify-self: center;
}

.review-mode__media {
  position: relative;
  /* Rounding lives on stage children so the 3×3 grid corners are not clipped. */
  width: 100%;
  min-height: 0;
  flex: 0 1 auto;
}

.review-mode__media :deep(.review-stage-media) {
  height: auto;
}

.review-mode__status {
  position: absolute;
  left: 50%;
  bottom: 16px;
  transform: translateX(-50%);
  padding: 8px 14px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.72);
  font-size: 0.9rem;
  pointer-events: none;
  z-index: 2;
}

.review-mode__meta {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  width: min(100%, 720px);
  margin: 0 auto;
  text-align: center;
  flex: 1 1 auto;
  min-height: 0;
}

.review-mode__controls {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 2px;
  height: 40px;
  padding: 0 4px 0 10px;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(255, 255, 255, 0.06);
  backdrop-filter: blur(10px);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06);
}

.review-mode__rating {
  display: inline-flex;
  align-items: center;
  height: 32px;
}

.review-mode__rating :deep(.v-rating) {
  align-items: center;
  height: 32px;
}

.review-mode__rating :deep(.v-rating__wrapper),
.review-mode__rating :deep(.v-rating__item) {
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.review-mode__rating :deep(.v-btn) {
  width: 28px !important;
  height: 28px !important;
  min-width: 28px !important;
  padding: 0 !important;
  margin: 0 !important;
  transition: transform 0.12s ease;
}

.review-mode__rating :deep(.v-btn:hover) {
  transform: scale(1.08);
}

.review-mode__rating :deep(.v-icon) {
  font-size: 18px !important;
  line-height: 1 !important;
  filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.45));
}

.review-mode__fav {
  width: 32px;
  height: 32px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: rgba(255, 255, 255, 0.82);
  cursor: pointer;
  transition: background 0.15s ease, color 0.15s ease, box-shadow 0.15s ease, transform 0.12s ease;
}

.review-mode__fav:hover {
  background: rgba(255, 255, 255, 0.1);
  transform: scale(1.06);
}

.review-mode__fav--on {
  background: rgba(236, 64, 122, 0.22);
  color: #ff8ab5;
  box-shadow: 0 0 0 1px rgba(236, 64, 122, 0.35);
}

.review-mode__assigned {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 8px;
  width: 100%;
}

.review-mode__assigned :deep(.v-chip) {
  margin: 0;
  height: 28px;
}

.review-mode__assigned :deep(.v-chip.tag-chip--colored:not(.tag-chip--muted)) {
  border: 1px solid rgba(255, 255, 255, 0.18);
  font-weight: 500;
}

.review-mode__assigned :deep(.v-chip:not(.tag-chip--colored):not(.tag-chip--muted)) {
  background: rgba(255, 255, 255, 0.1) !important;
  color: rgba(255, 255, 255, 0.92) !important;
  border: 1px solid rgba(255, 255, 255, 0.14);
}

.review-mode__assigned :deep(.v-chip.tag-chip--muted) {
  background: color-mix(in srgb, rgba(255, 255, 255, 0.08), var(--card-tag-accent) 10%) !important;
  color: rgba(255, 255, 255, 0.92) !important;
  border: 1px solid rgba(255, 255, 255, 0.12);
}

.review-mode__assigned :deep(.v-chip.tag-chip--muted.tag-chip--colored) {
  background: color-mix(
    in srgb,
    rgba(255, 255, 255, 0.08),
    var(--card-tag-accent) var(--card-tag-color-share, 36%)
  ) !important;
}

.review-mode__nav-wrap {
  position: relative;
  width: 56px;
  height: 56px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  align-self: center;
}

.review-mode__nav-progress {
  position: absolute;
  inset: 0;
  pointer-events: none;
  z-index: 0;
}

.review-mode__nav {
  position: relative;
  z-index: 1;
  width: 48px;
  height: 48px;
}

.review-mode__dock {
  padding: 12px 16px 18px;
  background: rgba(0, 0, 0, 0.4);
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}

.review-mode__inbox-done {
  display: flex;
  justify-content: center;
  margin-bottom: 12px;
}

.review-mode__hints {
  display: flex;
  flex-wrap: wrap;
  gap: 10px 16px;
  justify-content: center;
  font-size: 0.78rem;
  opacity: 0.75;
  margin-bottom: 10px;
}

.review-mode__hints kbd,
.review-mode__tag kbd {
  display: inline-block;
  min-width: 1.4em;
  padding: 1px 5px;
  margin-right: 4px;
  border-radius: 4px;
  border: 1px solid rgba(255, 255, 255, 0.25);
  background: rgba(255, 255, 255, 0.08);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.72rem;
  text-align: center;
}

.review-mode__tags-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 10px 16px;
  margin-bottom: 10px;
}

.review-mode__tags-source {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-height: 22px;
  font-size: 0.78rem;
  opacity: 0.8;
}

.review-mode__tags-spinner {
  color: rgba(255, 255, 255, 0.85);
}

.review-mode__tags-mode {
  display: inline-flex;
  padding: 2px;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  background: rgba(255, 255, 255, 0.05);
}

.review-mode__tags-mode-btn {
  border: 0;
  border-radius: 999px;
  padding: 4px 12px;
  background: transparent;
  color: inherit;
  font-size: 0.78rem;
  opacity: 0.7;
  cursor: pointer;
}

.review-mode__tags-mode-btn--on {
  background: rgba(var(--v-theme-primary), 0.28);
  opacity: 1;
}

.review-mode__tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 40px;
}

.review-mode__tag {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 220px;
  padding: 6px 12px;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  background: rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.92);
  cursor: pointer;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.05);
  transition: background 0.15s ease, border-color 0.15s ease, transform 0.12s ease, box-shadow 0.15s ease;
}

.review-mode__tag span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 0.85rem;
  font-weight: 500;
}

.review-mode__tag-focus-icon {
  opacity: 0.85;
  flex-shrink: 0;
}

.review-mode__tag:hover {
  background: rgba(255, 255, 255, 0.14);
  transform: translateY(-1px);
}

.review-mode__tag--focus:not(.review-mode__tag--colored) {
  border-style: dashed;
  background: rgba(255, 255, 255, 0.1);
}

.review-mode__tag--on:not(.review-mode__tag--colored) {
  background: rgba(var(--v-theme-primary), 0.28);
  border-color: rgb(var(--v-theme-primary));
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.08),
    0 0 0 1px rgba(var(--v-theme-primary), 0.2);
}

.review-mode__tag--colored {
  border-width: 1.5px;
}

.review-mode__tags-empty {
  text-align: center;
  font-size: 0.85rem;
}

@media (max-width: 900px) {
  .review-mode__stage {
    grid-template-columns: 1fr;
    grid-template-rows: auto 1fr auto;
  }

  .review-mode__nav--prev {
    justify-self: start;
  }

  .review-mode__nav--next {
    justify-self: end;
  }
}
</style>
