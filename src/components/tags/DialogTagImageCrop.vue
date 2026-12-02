<template>
  <v-dialog model-value :fullscreen="smAndDown" scrollable width="640" @update:model-value="emit('close')">
    <v-card rounded="xl">
      <DialogHeader
        icon="crop"
        :header="t('tags.cover_title')"
        :buttons="buttons"
        closable
        @close="emit('close')"
      />
      <v-card-text class="pa-4">
        <v-btn-toggle v-model="slot" mandatory divided density="comfortable" rounded="lg" class="mb-3" @update:model-value="resetCrop">
          <v-btn v-for="item in TAG_IMAGE_SLOTS" :key="item" :value="item" size="small">
            {{ t(`tags.photos_slot_${item}`) }}
          </v-btn>
        </v-btn-toggle>

        <div class="tag-crop__stage" :style="{aspectRatio: `${photo.width} / ${photo.height}`, width: `min(100%, ${(60 * photo.width / photo.height).toFixed(2)}vh)`}">
          <img :src="src" class="tag-crop__image" draggable="false" alt="">
          <div
            class="tag-crop__box"
            :style="boxStyle"
            @pointerdown.prevent="onPointerDown"
            @pointermove="onPointerMove"
            @pointerup="onPointerUp"
            @pointercancel="onPointerUp"
          />
        </div>

        <div class="d-flex align-center ga-3 mt-3">
          <v-icon size="18">mdi-magnify-minus-outline</v-icon>
          <v-slider
            v-model="zoom"
            :min="10"
            :max="100"
            :step="1"
            hide-details
            density="compact"
            :aria-label="t('tags.cover_zoom')"
            @update:model-value="touched = true; clampCenter()"
          />
          <v-icon size="18">mdi-magnify-plus-outline</v-icon>
        </div>
        <div class="d-flex align-center mt-1">
          <div class="text-caption text-medium-emphasis">{{ t('tags.cover_hint') }}</div>
          <v-spacer />
          <v-btn variant="text" size="small" prepend-icon="mdi-restore" @click="resetCrop">{{ t('tags.cover_auto') }}</v-btn>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, onMounted, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {resolveTagPhotoUrl} from '@/utils/thumbSource'
import {
  resolveCropRect,
  slotAspectRatio,
  TAG_IMAGE_SLOTS,
  type TagCrop,
  type TagImageSlot,
  type TagImageSlotInfo,
} from '@shared/tagCover'
import type {TagPhoto} from '@shared/tagPhotos'

const props = defineProps<{
  tagId: number
  photo: TagPhoto
  /** Card shape of the tag's category (width / height); the main image is cut to it. */
  cardAspectRatio?: number | null
  initialSlot?: TagImageSlot
  /** How the photo is used now, to start from the crop that is already set. */
  slots?: TagImageSlotInfo[]
}>()

const emit = defineEmits<{
  close: []
  saved: [slot: TagImageSlot]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const slot = ref<TagImageSlot>(props.initialSlot ?? 'main')
const src = computed(() => resolveTagPhotoUrl(appStore.dbPath, props.photo.id, false))
const ratio = computed(() => slotAspectRatio(slot.value, props.cardAspectRatio))

/** Centre of the crop and its size as a share of the largest crop of this shape that fits. */
const cx = ref(0.5)
const cy = ref(0.5)
const zoom = ref(100)
const touched = ref(false)
const busy = ref(false)

/** Largest crop of the slot's shape, as shares of the photo. */
const maxBox = computed(() => {
  const {width, height} = props.photo
  const photoRatio = width / height
  return photoRatio > ratio.value
    ? {w: ratio.value / photoRatio, h: 1}
    : {w: 1, h: photoRatio / ratio.value}
})
const box = computed(() => {
  const scale = zoom.value / 100
  const w = maxBox.value.w * scale
  const h = maxBox.value.h * scale
  return {x: cx.value - w / 2, y: cy.value - h / 2, w, h}
})
const boxStyle = computed(() => ({
  left: `${box.value.x * 100}%`,
  top: `${box.value.y * 100}%`,
  width: `${box.value.w * 100}%`,
  height: `${box.value.h * 100}%`,
}))

function clampCenter() {
  const {w, h} = box.value
  cx.value = Math.min(Math.max(cx.value, w / 2), 1 - w / 2)
  cy.value = Math.min(Math.max(cy.value, h / 2), 1 - h / 2)
}

/** Back to the automatic crop: the whole photo, the upper part of a tall one. */
function resetCrop() {
  touched.value = false
  const existing = props.slots?.find((info) => info.slot === slot.value && info.photoId === props.photo.id)?.crop
  if (existing) {
    const maxW = maxBox.value.w
    zoom.value = Math.min(100, Math.max(10, Math.round((existing.w / maxW) * 100)))
    cx.value = existing.x + existing.w / 2
    cy.value = existing.y + existing.h / 2
    clampCenter()
    return
  }
  const {width, height} = props.photo
  const rect = resolveCropRect(width, height, ratio.value, null)
  zoom.value = 100
  cx.value = (rect.x + rect.w / 2) / width
  cy.value = (rect.y + rect.h / 2) / height
  clampCenter()
}

onMounted(resetCrop)

let drag: {pointerId: number; startX: number; startY: number; cx: number; cy: number; width: number; height: number} | null = null

function onPointerDown(event: PointerEvent) {
  const stage = (event.currentTarget as HTMLElement).parentElement
  if (!stage) return
  const rect = stage.getBoundingClientRect()
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
  drag = {pointerId: event.pointerId, startX: event.clientX, startY: event.clientY, cx: cx.value, cy: cy.value, width: rect.width, height: rect.height}
}

function onPointerMove(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId) return
  touched.value = true
  cx.value = drag.cx + (event.clientX - drag.startX) / drag.width
  cy.value = drag.cy + (event.clientY - drag.startY) / drag.height
  clampCenter()
}

function onPointerUp(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointerId) return
  drag = null
}

const buttons = computed(() => [{
  icon: 'check',
  text: t('common.save'),
  color: 'success',
  variant: 'flat',
  loading: busy.value,
  action: save,
}])

async function save() {
  if (busy.value) return
  busy.value = true
  try {
    const crop: TagCrop | null = touched.value || props.slots?.some((info) => info.slot === slot.value && info.crop)
      ? {x: box.value.x, y: box.value.y, w: box.value.w, h: box.value.h}
      : null
    await typedApi.setTagImageSlot(props.tagId, slot.value, {photoId: props.photo.id, crop})
    emit('saved', slot.value)
    emit('close')
  } catch (error) {
    setNotification({
      type: 'error',
      title: t('common.error'),
      text: error instanceof Error ? error.message : t('tags.photos_set_main_failed'),
    })
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.tag-crop__stage {
  position: relative;
  margin: 0 auto;
  overflow: hidden;
  border-radius: 12px;
  background: rgb(var(--v-theme-surface-variant));
  touch-action: none;
  user-select: none;
}

.tag-crop__image {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
  pointer-events: none;
}

.tag-crop__box {
  position: absolute;
  border: 2px solid rgb(var(--v-theme-primary));
  box-shadow: 0 0 0 9999px rgb(0 0 0 / 55%);
  cursor: move;
}
</style>
