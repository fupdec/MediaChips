<template>
  <!-- GRID / IMAGE-ONLY VIEW -->
  <div
    v-if="Number(ITEMS.view) === 1 || Number(ITEMS.view) === 4"
    @mouseenter="photoSlideshow.start"
    @mouseleave="photoSlideshow.stop"
  >
      <!-- No photo yet: soft initials tile instead of the "unavailable" glyph. -->
      <v-responsive
        v-if="isMainImageMissing"
        :aspect-ratio="meta?.imageAspectRatio || 1"
        class="main-img tag-thumb-placeholder"
        @click="openTagPage"
      >
        <div class="tag-thumb-placeholder__inner">
          <span class="tag-thumb-placeholder__initials">{{ initials }}</span>
        </div>
      </v-responsive>
      <v-img
        :transition="IMG_NO_TRANSITION"
        v-else
        :src="mainImageSrc"
        :aspect-ratio="meta?.imageAspectRatio"
        class="main-img"
        cover
        @click="openTagPage"
        @error="onImageError('main')"
      />

      <template v-if="photoSlideshow.armed.value">
        <v-img
          v-for="layer in [0, 1] as const"
          :key="layer"
          :transition="IMG_NO_TRANSITION"
          :src="photoSlideshow.layerSrc.value[layer] ?? undefined"
          :aspect-ratio="meta?.imageAspectRatio"
          class="photo-slide"
          :class="{
            'photo-slide--on': photoSlideshow.activeLayer.value === layer,
            'photo-slide--idle': photoSlideshow.activeLayer.value === null,
          }"
          cover
        />
      </template>

      <v-btn
        icon="mdi-image-multiple-outline"
        size="x-small"
        variant="flat"
        class="photos-quick"
        :title="t('tags.photos_quick_view')"
        :aria-label="t('tags.photos_quick_view')"
        @click.stop="openPhotosViewer"
      />

      <template v-if="Number(ITEMS.view) === 1">
        <div v-if="meta?.country" class="country">
          <div
            v-for="i in countries"
            :key="i"
            class="flag-icon"
          >
            <country-flag
              :country="getFlag(i)"
              size="normal"
              :title="i"
            />
          </div>
        </div>
      </template>
  </div>

  <!-- LIST VIEW -->
  <div
    v-else-if="Number(ITEMS.view) === 5"
    class="tag-list-thumb"
  >
    <v-img
        :transition="IMG_NO_TRANSITION"
      :src="mainImageSrc"
      :aspect-ratio="meta?.imageAspectRatio"
      class="main-img"
      cover
      @click="openTagPage"
      @error="onImageError('main')"
    />
  </div>

  <!-- CHIP VIEW -->
  <span
    v-else-if="Number(ITEMS.view) === 2"
    class="tag-chip-avatar-wrap"
  >
    <v-avatar
      class="tag-chip-avatar"
      rounded="circle"
      @click="openTagPage"
    >
      <v-img
        :transition="IMG_NO_TRANSITION"
        :src="avatar"
        cover
        @error="onChipImageError"
      />
    </v-avatar>
  </span>
</template>

<script setup lang="ts">
import {getTagInitials} from '@/utils/tagInitials'
import {IMG_NO_TRANSITION} from '@/utils/imgTransition'
import { reactive, computed, watch, ref } from 'vue'
import { useRouter } from 'vue-router'
import path from 'path-browserify'
import CountryFlag from '@/components/ui/CountryFlagLazy.vue'
import { parseCountries, getCountryCode } from '@/utils/country'

import { useAppStore } from '@/stores/app'
import { useItemsStore } from '@/stores/items'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {checkFileExists} from '@/services/fileService'
import {hideHoverImage} from '@/services/hoverService'
import {setNotification} from '@/services/notificationService'
import {useTagPhotoSlideshow} from '@/composable/tagPhotoSlideshow'
import {openTagPhotosViewer} from '@/composable/openTagPhotos'
import {useI18n} from 'vue-i18n'
import {
  getCachedThumb,
  invalidateTagThumbCaches,
  isThumbKnownMissing,
  markThumbMissing,
  setCachedThumb,
  tagThumbKey,
} from '@/utils/thumbDisplayCache'
import {isThumbUnavailable, resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {IMAGE_UNAVAILABLE_URL} from '@/utils/imageSource'
import type {Meta, Tag} from '@/types/stores'

type TagImageType = 'main' | 'avatar'

const props = withDefaults(defineProps<{
  tag: Tag
  meta: Meta
  upd?: number[]
  previewActive?: boolean
}>(), {
  upd: () => [],
  previewActive: true,
})

const appStore = useAppStore()
const itemsStore = useItemsStore()
const router = useRouter()

const images = reactive<Record<TagImageType, string | null>>({
  main: null,
  avatar: null,
})

const ITEMS = computed(() => itemsStore)

const {t} = useI18n()
const openPhotosViewer = async () => {
  const shown = await openTagPhotosViewer({
    dbPath: appStore.dbPath,
    metaId: props.meta.id,
    tagId: props.tag.id,
    t,
  })
  if (!shown) setNotification({type: 'info', text: t('tags.photos_empty_quick')})
}

const photoSlideshow = useTagPhotoSlideshow(
  () => Number(props.tag.id),
  () => Number(props.meta?.imageAspectRatio) || null,
)

const countries = computed(() =>
  parseCountries(typeof props.tag.country === 'string' ? props.tag.country : undefined)
)

const failedImageTypes = reactive(new Set<TagImageType>())
const lastHandledThumbRefresh = ref<number | null>(null)

const mainImageSrc = computed(() => {
  if (images.main && !failedImageTypes.has('main') && !isThumbUnavailable(images.main)) {
    return images.main
  }

  return IMAGE_UNAVAILABLE_URL
})

// Only after the lookup finished — avoids a placeholder flash while loading.
const isMainImageMissing = computed(() => mainImageSrc.value === IMAGE_UNAVAILABLE_URL && images.main !== null)

const initials = computed(() => getTagInitials(props.tag.name))

const avatar = computed(() => {
  if (images.avatar && !failedImageTypes.has('avatar') && !isThumbUnavailable(images.avatar)) {
    return images.avatar
  }
  if (images.main && !failedImageTypes.has('main') && !isThumbUnavailable(images.main)) {
    return images.main
  }
  return IMAGE_UNAVAILABLE_URL
})

function getImageTypes(): TagImageType[] {
  if (Number(ITEMS.value.view) === 2) {
    return ['avatar', 'main']
  }
  if (Number(ITEMS.value.view) === 4 || Number(ITEMS.value.view) === 5) {
    return ['main']
  }
  return ['main']
}

const resolveTagThumbFilePath = (type: TagImageType) =>
  path.join(
    appStore.dbPath,
    'meta',
    String(props.meta.id),
    `${props.tag.id}_${type}.jpg`,
  )

const applyCachedImages = () => {
  for (const type of getImageTypes()) {
    if (isThumbKnownMissing(tagThumbKey(props.meta.id, props.tag.id, type))) {
      images[type] = IMAGE_UNAVAILABLE_URL
      continue
    }
    const cached = getCachedThumb(tagThumbKey(props.meta.id, props.tag.id, type))
    if (cached) {
      images[type] = isThumbUnavailable(cached) ? IMAGE_UNAVAILABLE_URL : cached
    }
  }
}

const getImages = async ({cacheBust = false} = {}) => {
  for (const type of getImageTypes()) {
    if (failedImageTypes.has(type)) continue

    const cacheKey = tagThumbKey(props.meta.id, props.tag.id, type)

    if (!cacheBust && isThumbKnownMissing(cacheKey)) {
      images[type] = IMAGE_UNAVAILABLE_URL
      continue
    }

    if (!cacheBust) {
      const cached = getCachedThumb(cacheKey)
      if (cached) {
        images[type] = isThumbUnavailable(cached) ? IMAGE_UNAVAILABLE_URL : cached
        continue
      }
    }

    if (!cacheBust && images[type] && images[type] !== IMAGE_UNAVAILABLE_URL) continue

    // The main photo is requested at once: waiting for the batched existence check first
    // delayed every tag card by a round trip. A missing one answers 404 -> onImageError.
    // Avatars are optional and usually absent, so they are still checked to avoid 404 noise.
    if (type !== 'main' && !await checkFileExists(resolveTagThumbFilePath(type))) {
      images[type] = IMAGE_UNAVAILABLE_URL
      markThumbMissing(cacheKey)
      continue
    }

    const src = resolveTagThumbDisplayUrl({
      dbPath: appStore.dbPath,
      metaId: props.meta.id,
      tagId: props.tag.id,
      type,
      cacheBust,
    })
    setCachedThumb(cacheKey, src)

    images[type] = src
  }
}

const onImageError = (type: TagImageType) => {
  images[type] = IMAGE_UNAVAILABLE_URL
  markThumbMissing(tagThumbKey(props.meta.id, props.tag.id, type))
}

const onChipImageError = () => {
  if (images.avatar && !failedImageTypes.has('avatar')) {
    failedImageTypes.add('avatar')
    images.avatar = null
    return
  }

  images.main = IMAGE_UNAVAILABLE_URL
  markThumbMissing(tagThumbKey(props.meta.id, props.tag.id, 'main'))
}

const openTagPage = () => {
  router.push({
    path: '/tag',
    query: {
      metaId: props.meta.id,
      tagId: props.tag.id,
      mediaTypeId: getDefaultMediaTypeId(appStore.mediaTypes),
    },
  })
  hideHoverImage()
}

const getFlag = (name: string) => getCountryCode(name)

const clearLoadedImages = () => {
  failedImageTypes.clear()
  for (const type of getImageTypes()) {
    images[type] = null
  }
}

const reloadTagThumbs = ({cacheBust = false} = {}) => {
  failedImageTypes.clear()
  clearLoadedImages()
  void getImages({cacheBust})
}

const handleThumbRefresh = (version: number) => {
  if (lastHandledThumbRefresh.value === version) return
  lastHandledThumbRefresh.value = version
  invalidateTagThumbCaches(props.meta.id, props.tag.id)
  reloadTagThumbs({cacheBust: true})
}

watch(() => props.previewActive, (active) => {
  if (active) {
    const version = itemsStore.thumbRefreshKeys[Number(props.tag.id)]
    if (version != null && version !== lastHandledThumbRefresh.value) {
      handleThumbRefresh(version)
      return
    }

    applyCachedImages()
    void getImages()
    return
  }
  // Keep last srcs mounted — nulling mid-load races Vuetify VImg pollForSize.
}, { immediate: true })

watch(
  () => props.upd,
  (arr) => {
    if (arr.includes(props.tag.id)) {
      reloadTagThumbs({cacheBust: true})
    }
  },
)

watch(
  () => itemsStore.thumbRefreshKeys[Number(props.tag.id)],
  (version, prev) => {
    if (version == null || version === prev) return
    handleThumbRefresh(version)
  },
)
</script>
