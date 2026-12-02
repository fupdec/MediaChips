<template>
  <v-dialog model-value :fullscreen="smAndDown" scrollable width="680" @update:model-value="emit('close')">
    <v-card rounded="xl">
      <DialogHeader
        icon="crop"
        :header="t('tags.cover_title')"
        :buttons="buttons"
        closable
        @close="emit('close')"
      />
      <v-card-text class="px-4 pt-0 pb-4">
        <v-tabs v-model="slot" color="primary" grow density="compact" class="mb-2">
          <v-tab v-for="item in TAG_IMAGE_SLOTS" :key="item" :value="item" :prepend-icon="SLOT_ICONS[item]">
            {{ t(`tags.photos_slot_${item}`) }}
          </v-tab>
        </v-tabs>

        <div class="tag-crop__card">
          <AdvancedCropper
            :key="`${photo.id}-${slot}`"
            ref="cropper"
            class="tag-crop__cropper"
            :src="src"
            :stencil-props="{aspectRatio: ratio}"
            :auto-zoom="true"
            @ready="onReady"
          />
          <div class="tag-crop__tools" role="toolbar" :aria-label="t('image.cropper.tools')">
            <div v-for="(group, groupIndex) in toolGroups" :key="groupIndex" class="tag-crop__tools-group">
              <v-btn
                v-for="tool in group"
                :key="tool.id"
                icon
                size="small"
                variant="text"
                density="comfortable"
                :aria-label="tool.label"
                v-tooltip:top="tool.label"
                @click="tool.action"
              >
                <v-icon size="20">{{ tool.icon }}</v-icon>
              </v-btn>
            </div>
          </div>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {Cropper as AdvancedCropper} from 'vue-advanced-cropper'
import 'vue-advanced-cropper/dist/style.css'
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

const SLOT_ICONS: Record<TagImageSlot, string> = {
  main: 'mdi-image-outline',
  avatar: 'mdi-account-circle-outline',
  header: 'mdi-panorama-variant-outline',
}

interface CropperRect {
  width: number
  height: number
  left: number
  top: number
}
type CropperTransform = (context: {coordinates: CropperRect; imageSize: {width: number; height: number}}) => Partial<CropperRect>
interface CropperInstance {
  getResult: () => {coordinates?: CropperRect} | null
  setCoordinates: (transform: CropperTransform | CropperTransform[] | Partial<CropperRect>) => void
  zoom: (factor: number) => void
  reset: () => Promise<void> | void
}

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
const cropper = ref<CropperInstance | null>(null)
const busy = ref(false)
const src = computed(() => resolveTagPhotoUrl(appStore.dbPath, props.photo.id, false))
const ratio = computed(() => slotAspectRatio(slot.value, props.cardAspectRatio))

/** Pixel rect the crop starts from: the one already saved for this slot or the automatic one. */
function startRect(): {rect: TagCrop; auto: boolean} {
  const {width, height} = props.photo
  const existing = props.slots?.find((info) => info.slot === slot.value && info.photoId === props.photo.id)?.crop
  if (existing) return {rect: {x: existing.x * width, y: existing.y * height, w: existing.w * width, h: existing.h * height}, auto: false}
  return {rect: resolveCropRect(width, height, ratio.value, null), auto: true}
}

function applyStart() {
  const {rect} = startRect()
  cropper.value?.setCoordinates({left: rect.x, top: rect.y, width: rect.w, height: rect.h})
}

function onReady() {
  applyStart()
}

const centerTransform: CropperTransform = ({coordinates, imageSize}) => ({
  left: (imageSize.width - coordinates.width) / 2,
  top: (imageSize.height - coordinates.height) / 2,
})

const toolGroups = computed(() => [
  [
    {
      id: 'maximize',
      icon: 'mdi-arrow-expand-all',
      label: t('image.cropper.maximize'),
      action: () => cropper.value?.setCoordinates([
        ({imageSize}) => ({width: imageSize.width, height: imageSize.height}),
        centerTransform,
      ]),
    },
    {
      id: 'fit-width',
      icon: 'mdi-arrow-expand-horizontal',
      label: t('image.cropper.fit_width'),
      action: () => cropper.value?.setCoordinates([
        ({coordinates, imageSize}) => ({width: imageSize.width, height: imageSize.width * coordinates.height / coordinates.width}),
        centerTransform,
      ]),
    },
    {
      id: 'fit-height',
      icon: 'mdi-arrow-expand-vertical',
      label: t('image.cropper.fit_height'),
      action: () => cropper.value?.setCoordinates([
        ({coordinates, imageSize}) => ({width: imageSize.height * coordinates.width / coordinates.height, height: imageSize.height}),
        centerTransform,
      ]),
    },
    {id: 'center', icon: 'mdi-image-filter-center-focus', label: t('image.cropper.center'), action: () => cropper.value?.setCoordinates([centerTransform])},
  ],
  [
    {id: 'zoom-in', icon: 'mdi-magnify-plus-outline', label: t('image.cropper.zoom_in'), action: () => cropper.value?.zoom(1.25)},
    {id: 'zoom-out', icon: 'mdi-magnify-minus-outline', label: t('image.cropper.zoom_out'), action: () => cropper.value?.zoom(0.8)},
  ],
  [
    {id: 'auto', icon: 'mdi-restore', label: t('tags.cover_auto'), action: () => applyStart()},
  ],
])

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
  const coordinates = cropper.value?.getResult()?.coordinates
  if (!coordinates) return
  busy.value = true
  try {
    const {width, height} = props.photo
    const picked: TagCrop = {
      x: Math.max(0, coordinates.left / width),
      y: Math.max(0, coordinates.top / height),
      w: Math.min(1, coordinates.width / width),
      h: Math.min(1, coordinates.height / height),
    }
    // A crop that equals the automatic one is stored as "auto", so it keeps following the shape rules.
    const auto = resolveCropRect(width, height, ratio.value, null)
    const sameAsAuto = Math.abs(picked.x - auto.x / width) < 0.003 && Math.abs(picked.y - auto.y / height) < 0.003 &&
      Math.abs(picked.w - auto.w / width) < 0.003 && Math.abs(picked.h - auto.h / height) < 0.003
    const crop = sameAsAuto ? null : picked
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
.tag-crop__card {
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 14px;
  background: #111;
}

.tag-crop__cropper {
  width: 100%;
  height: clamp(260px, 50vh, 520px);
  background: #111;
}

.tag-crop__tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 4px 12px;
  padding: 6px 10px;
  border-top: 1px solid rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.85);
}

.tag-crop__tools-group {
  display: flex;
  align-items: center;
  gap: 2px;
}

.tag-crop__tools-group + .tag-crop__tools-group {
  padding-inline-start: 12px;
  border-inline-start: 1px solid rgba(255, 255, 255, 0.14);
}

.tag-crop__tools :deep(.v-btn:hover) {
  background: rgba(255, 255, 255, 0.1);
}
</style>
