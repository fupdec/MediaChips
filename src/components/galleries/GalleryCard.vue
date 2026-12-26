<template>
  <!-- Same markup and global classes (item.scss) as a media/tag card in the card view,
       so galleries look and behave like the other grids. -->
  <div
    class="item item-tag item-view-1 item--fluid item__size-3 gallery-card"
    :class="{favorite: gallery.favorite}"
    :data-gallery-id="gallery.id"
  >
    <v-card
      class="item_wrapper"
      variant="flat"
      :hover="true"
    >
      <div class="item_preview">
        <GalleryThumb
          v-if="gallery.coverMediaId"
          :media-id="gallery.coverMediaId"
          :count="gallery.imageCount"
          retryable
          :aspect-ratio="aspectRatio"
          :transition="false"
          class="main-img"
          cover
          @click="emit('open')"
        />
        <v-responsive
          v-else
          :aspect-ratio="aspectRatio"
          class="main-img main-img--placeholder gallery-card__placeholder"
          @click="emit('open')"
        >
          <v-icon size="40">mdi-image-album</v-icon>
          <GalleryCount v-if="gallery.imageCount" :count="gallery.imageCount"/>
        </v-responsive>

        <!-- Compact "★ 4" when rated, like media/tag cards. -->
        <div
          v-if="gallery.rating > 0"
          class="item-rating-badge"
          aria-hidden="true"
        >
          <v-icon size="13" icon="mdi-star"/>
          <span>{{ ratingText }}</span>
        </div>

        <button
          type="button"
          class="fav-btn item-favorite-native gallery-card__fav"
          :class="{'item-favorite-native--on': gallery.favorite}"
          :aria-label="t('galleries.favorite')"
          :aria-pressed="gallery.favorite"
          :disabled="pending"
          @click.stop="toggleFavorite"
          @dblclick.stop
        >
          <i class="v-icon mdi" :class="gallery.favorite ? 'mdi-heart' : 'mdi-heart-outline'" aria-hidden="true"/>
        </button>
      </div>

      <div
        class="description"
        tabindex="0"
        role="button"
        @click="emit('open')"
        @keydown.enter="emit('open')"
      >
        <div class="item-title">
          <span :title="gallery.title">{{ gallery.title }}</span>
        </div>
        <div class="gallery-card__meta" :title="subtitle">{{ subtitle }}</div>
      </div>
    </v-card>
  </div>
</template>

<script setup lang="ts">
import GalleryCount from './GalleryCount.vue'
import GalleryThumb from './GalleryThumb.vue'
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import type {GalleryListItem} from '@shared/galleries'

const props = defineProps<{
  gallery: GalleryListItem
  subtitle: string
  aspectRatio: number
}>()

const emit = defineEmits<{
  open: []
  changed: [gallery: GalleryListItem]
}>()

const {t} = useI18n()
const pending = ref(false)

const ratingText = computed(() => {
  const value = Number(props.gallery.rating)
  return Number.isInteger(value) ? String(value) : value.toFixed(1)
})

async function toggleFavorite() {
  if (pending.value) return
  pending.value = true
  try {
    const res = await typedApi.updateGallery(props.gallery.id, {favorite: !props.gallery.favorite})
    emit('changed', res.data.gallery)
  } catch (error) {
    setNotification({
      type: 'error',
      title: t('common.error'),
      text: error instanceof Error ? error.message : t('common.unknown'),
    })
  } finally {
    pending.value = false
  }
}
</script>

<style scoped>
/* ItemFavorite keeps these in its own scoped styles; the placement comes from item.scss. */
.gallery-card__fav {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 0;
  background: transparent;
  color: var(--item-rating-favorite-muted-color, #eee);
  cursor: pointer;
}

.gallery-card__fav.item-favorite-native--on {
  color: #e91e63;
}

.gallery-card__fav:focus-visible,
.description:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.gallery-card__placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  color: rgba(var(--v-theme-on-surface), 0.35);
}

.gallery-card__placeholder :deep(.v-responsive__content) {
  display: flex;
  flex-direction: column;
  gap: 4px;
  align-items: center;
  justify-content: center;
}

/* Two short lines (title + meta): even padding around them and a small step between,
   instead of the generic title padding from item.scss that left big gaps. */
.gallery-card.item-view-1 .description {
  padding: 0.6em 0.8em 0.7em;
}

.gallery-card.item-view-1 .description .item-title {
  margin: 0 0 0.2em !important;
  padding: 0;
  line-height: 1.25;
}

.gallery-card__meta {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 0.8em;
  line-height: 1.3;
  color: rgba(var(--v-theme-on-surface), 0.6);
}
</style>
