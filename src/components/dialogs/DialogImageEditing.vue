<template>
  <v-dialog
    :activator="detached || noActivator ? undefined : 'parent'"
    v-model="dialog"
    scrollable
    width="880"
    :fullscreen="xs"
  >
    <template v-if="!noActivator" v-slot:activator="{ props: activatorProps }">
      <v-btn
        v-if="compact"
        v-bind="activatorProps"
        :class="activatorClass"
        :size="size"
        :variant="variant"
        color="primary"
        icon
        rounded="lg"
        :aria-label="t('image.edit_image')"
        v-tooltip:[tooltipLocation]="t('image.edit_image')"
      >
        <v-icon :size="iconSize">mdi-image-edit-outline</v-icon>
      </v-btn>
      <v-btn
        v-else
        v-bind="activatorProps"
        size="small"
        variant="flat"
        color="primary"
        rounded="xl"
        :class="activatorClass || 'pa-2 ma-2'"
        prepend-icon="mdi-image-edit-outline"
        :text="t('image.edit_image')"
      />
    </template>
    <template v-slot:default="{ isActive }">
      <v-card
        rounded="xl"
        data-image-drop
        @dragenter="onDragOver"
        @dragover="onDragOver"
        @dragleave="onDragLeave"
        @drop="onDrop"
      >
        <DialogHeader
          icon="image-edit-outline"
          @close="isActive.value = false"
          :header="t('image.editing_image')"
          :buttons="buttons"
          closable
        />

        <v-card-text class="d-flex flex-column pa-4">
          <div class="image-pick-bar">
            <v-alert
              type="info"
              variant="tonal"
              density="compact"
              rounded="lg"
              icon="mdi-image-plus-outline"
              class="image-pick-bar__hint text-body-2"
            >
              <i18n-t keypath="image.drop_hint" tag="span">
                <template #shortcut><v-hotkey keys="cmd+v" inline /></template>
              </i18n-t>
            </v-alert>
            <div class="image-pick-bar__actions">
              <v-btn
                size="small"
                variant="tonal"
                color="primary"
                rounded="lg"
                prepend-icon="mdi-file-image-outline"
                @click="systemInput?.click()"
              >
                {{ t('image.pick_system') }}
              </v-btn>
              <v-btn
                size="small"
                variant="tonal"
                color="primary"
                rounded="lg"
                prepend-icon="mdi-folder-image"
                @click="browseDialog = true"
              >
                {{ t('image.pick_browse') }}
              </v-btn>
              <v-btn
                v-if="suggestQuery"
                size="small"
                variant="tonal"
                color="primary"
                rounded="lg"
                prepend-icon="mdi-image-search-outline"
                @click="suggestDialog = true"
              >
                {{ t('image.suggest_library') }}
              </v-btn>
              <input
                ref="systemInput"
                type="file"
                class="d-none"
                :accept="IMAGE_ACCEPT"
                @change="onSystemPick"
              />
            </div>
          </div>

          <div v-if="src" class="cropper-card">
          <div class="cropper-block">
            <AdvancedCropper
              v-if="src && dialog"
              :key="src"
              @change="updateSize"
              @ready="cropperReady = true"
              :src="src"
              :stencil-props="options"
              :auto-zoom="true"
              ref="cropper"
              class="cropper"
            />
            <div v-if="width && height" class="cropper-size">
              <v-icon
                v-if="width < minWidth || height < minHeight"
                color="error"
                class="mr-1"
                size="small"
              >
                mdi-alert
              </v-icon>
              <v-icon v-else color="success" class="mr-1" size="small">
                mdi-check
              </v-icon>
              {{ width }} x {{ height }}
            </div>
          </div>

          <div
            v-if="src"
            class="cropper-tools"
            role="toolbar"
            :aria-label="t('image.cropper.tools')"
          >
            <div v-for="(group, groupIndex) in toolGroups" :key="groupIndex" class="cropper-tools__group">
              <v-btn
                v-for="tool in group"
                :key="tool.id"
                icon
                size="small"
                variant="text"
                density="comfortable"
                :disabled="!cropperReady"
                :aria-label="tool.label"
                v-tooltip:top="tool.label"
                @click="tool.action"
              >
                <v-icon size="20">{{ tool.icon }}</v-icon>
              </v-btn>
            </div>
          </div>
          </div>
          <div
            v-else-if="dialog"
            class="cropper-empty"
            role="button"
            tabindex="0"
            @click="systemInput?.click()"
            @keydown.enter.prevent="systemInput?.click()"
          >
            <v-icon size="56" class="mb-2">mdi-image-plus-outline</v-icon>
            <div class="text-subtitle-1 font-weight-medium">{{ t('image.drop_or_click_upload') }}</div>
          </div>
        </v-card-text>
        <div v-if="dragActive" class="image-drop-overlay" aria-hidden="true">
          <v-icon size="64" class="mb-3">mdi-image-plus-outline</v-icon>
          <div class="text-h6">{{ t('image.drop_release') }}</div>
        </div>
      </v-card>

      <DialogBrowseFolder
        v-model="browseDialog"
        :header="t('image.pick_browse_header')"
        :file-extensions="IMAGE_EXTENSIONS"
        :z-index="2700"
        persistent
        @confirm="onBrowsePick"
      />

      <TagImageSuggestions
        v-if="suggestQuery && suggestDialog"
        v-model="suggestDialog"
        :query="suggestQuery"
        @pick="applyPickedImage"
      />
      <DialogConfirm
        v-if="dialogImageDeleting"
        variant="delete"
        :dialog="dialogImageDeleting"
        @delete="deleteFile"
        @close="dialogImageDeleting = false"
        :text="textDialogDelete"
      />
    </template>
  </v-dialog>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, onBeforeUnmount, watch, nextTick, type PropType} from 'vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {useNotificationsStore} from '@/stores/notifications'
import {typedApi} from '@/services/typedApi'
import {createImage, deleteLocalFile} from '@/services/fileService'
import {extractColorFromCanvas, isMainTagImagePath, parseLocalFilePathFromApiUrl} from '@/utils/colorFromImage'
import {revokeImageObjectUrl} from '@/utils/imageSource'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import TagImageSuggestions from '@/components/dialogs/TagImageSuggestions.vue'
import {
  IMAGE_ACCEPT,
  IMAGE_EXTENSIONS,
  blobToDataUrl,
  canDecodeImage,
  isImageFile,
  isImageFileName,
} from '@/utils/imageFiles'

interface CropperRect {
  width: number
  height: number
  left: number
  top: number
}

interface CropperTransformContext {
  coordinates: CropperRect
  imageSize: { width: number; height: number }
}

type CropperTransform = (context: CropperTransformContext) => Partial<CropperRect>

interface CropperInstance {
  getResult: () => { canvas?: HTMLCanvasElement } | null
  setCoordinates: (transform: CropperTransform | CropperTransform[]) => void
  zoom: (factor: number) => void
  rotate: (angle: number) => void
  flip: (horizontal: boolean, vertical: boolean) => void
  reset: () => Promise<void> | void
}

interface CropperTool {
  id: string
  icon: string
  label: string
  action: () => void
}


// Cropper импорт
import type {TagImageSlot} from '@shared/tagCover'
import {Cropper as AdvancedCropper} from 'vue-advanced-cropper'
import 'vue-advanced-cropper/dist/style.css'

// Props
const props = defineProps({
  image: {
    type: String,
    default: ''
  },
  options: {
    type: Object,
    default: () => ({})
  },
  imagePath: {
    type: String,
    default: ''
  },
  minWidth: {
    type: Number,
    default: 100
  },
  minHeight: {
    type: Number,
    default: 100
  },
  /** Tag name: when set, the picker offers CLIP matches from the library. */
  suggestQuery: {
    type: String,
    default: '',
  },
  detached: {
    type: Boolean,
    default: false,
  },
  /**
   * Set for the main image, avatar or header of a tag: the edited picture is added to the tag's
   * photos and the slot is cut from it, instead of overwriting `imagePath`.
   */
  tagSlot: {
    type: Object as PropType<{tagId: number; slot: TagImageSlot} | null>,
    default: null,
  },
  activatorClass: {
    type: String,
    default: '',
  },
  compact: {
    type: Boolean,
    default: false,
  },
  variant: {
    type: String as PropType<'flat' | 'text' | 'elevated' | 'outlined' | 'plain' | 'tonal'>,
    default: 'tonal',
  },
  size: {
    type: String,
    default: 'small',
  },
  iconSize: {
    type: Number,
    default: 18,
  },
  tooltipLocation: {
    type: String as PropType<'top' | 'bottom' | 'start' | 'end'>,
    default: 'top',
  },
  /** No built-in button: the parent opens the dialog through the exposed `open()`. */
  noActivator: {
    type: Boolean,
    default: false,
  },
})

// Emits
export interface ImageEditedPayload {
  extractedColor?: string
}

const emit = defineEmits<{
  close: []
  edited: [payload?: ImageEditedPayload]
}>()

// Stores
const notificationsStore = useNotificationsStore()
const {xs} = useDisplay()
const {t} = useI18n()

// Refs
const cropper = ref<CropperInstance | null>(null)
const systemInput = ref<HTMLInputElement | null>(null)
const browseDialog = ref(false)
const suggestDialog = ref(false)
const dialogImageDeleting = ref(false)
const dialog = ref(false)
const cropperReady = ref(false)

// Cropper data
const src = ref<string | null>(null)
const cropperObjectUrl = ref<string | null>(null)
const width = ref<number | null>(null)
const height = ref<number | null>(null)

const revokeCropperObjectUrl = () => {
  revokeImageObjectUrl(cropperObjectUrl.value)
  cropperObjectUrl.value = null
}

const resolveCropperSrc = async (image: string): Promise<string | null> => {
  if (!image) return null
  if (image.startsWith('data:') || image.startsWith('blob:')) return image

  const filePath = props.imagePath || parseLocalFilePathFromApiUrl(image)
  if (!filePath) return image

  try {
    const response = await typedApi.getFileBlob({url: filePath})
    revokeCropperObjectUrl()
    cropperObjectUrl.value = URL.createObjectURL(response.data)
    return cropperObjectUrl.value
  } catch (error) {
    console.error('Failed to load cropper image:', error)
    return image
  }
}

const syncCropperSrc = async () => {
  src.value = await resolveCropperSrc(props.image)
}

// Buttons
const buttons = computed(() => {
  const actions = []

  if (props.image) {
    actions.push({
      icon: 'delete',
      text: t('common.delete'),
      color: 'error',
      variant: 'flat',
      action: () => {
        dialogImageDeleting.value = true
      },
    })
  }

  actions.push({
    icon: 'content-save',
    text: t('common.save'),
    color: 'success',
    variant: 'flat',
    action: crop,
  })

  return actions
})

// Computed
const textDialogDelete = computed(() => {
  return t('image.delete_confirm')
})

// Methods
// Picking / dropping / pasting an image
const handleFileError = (error: unknown) => {
  console.error('File upload error:', error)

  notificationsStore.setNotification({
    context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
    type: 'error',
    title: t('image.upload_error'),
    text: t('image.upload_failed')
  })
}

const rejectNotImage = () => {
  notificationsStore.setNotification({
    context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
    type: 'error',
    title: t('image.upload_error'),
    text: t('image.not_an_image'),
  })
}

/** Shared tail of both pickers: the bytes must decode as an image before the cropper sees them. */
const applyPickedImage = async (blob: Blob, name: string) => {
  if (!isImageFile({name, type: blob.type})) return rejectNotImage()
  try {
    const dataUrl = await blobToDataUrl(blob)
    if (!(await canDecodeImage(dataUrl))) return rejectNotImage()
    revokeCropperObjectUrl()
    cropperReady.value = false
    src.value = dataUrl
  } catch (error) {
    handleFileError(error)
  }
}

// Standard OS file dialog
const onSystemPick = async (event: Event) => {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  await applyPickedImage(file, file.name)
}

// App's own file browser (server-side path -> blob through the file endpoint)
const onBrowsePick = async (paths: string[]) => {
  const filePath = paths[0]
  if (!filePath) return
  if (!isImageFileName(filePath)) return rejectNotImage()
  try {
    const response = await typedApi.getFileBlob({url: filePath})
    await applyPickedImage(response.data, filePath)
  } catch (error) {
    handleFileError(error)
  }
}

// Drag & drop anywhere on the dialog (the global media drop overlay stays out of dialogs)
const dragActive = ref(false)
const hasFiles = (event: DragEvent) => Array.from(event.dataTransfer?.types || []).includes('Files')

const onDragOver = (event: DragEvent) => {
  if (!hasFiles(event)) return
  event.preventDefault()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy'
  dragActive.value = true
}

const onDragLeave = (event: DragEvent) => {
  const next = event.relatedTarget
  if (next instanceof Node && (event.currentTarget as HTMLElement | null)?.contains(next)) return
  dragActive.value = false
}

const onDrop = async (event: DragEvent) => {
  if (!hasFiles(event)) return
  event.preventDefault()
  event.stopPropagation()
  dragActive.value = false
  const files = Array.from(event.dataTransfer?.files || [])
  // Exactly one image; anything else (several files, folders, videos) is refused.
  if (files.length !== 1) return rejectNotImage()
  await applyPickedImage(files[0], files[0].name)
}

// Ctrl+V with an image in the clipboard
const onPaste = async (event: ClipboardEvent) => {
  if (!dialog.value) return
  const file = Array.from(event.clipboardData?.files || []).find(f => f.type.startsWith('image/'))
  if (!file) return
  event.preventDefault()
  await applyPickedImage(file, file.name && /\.\w+$/.test(file.name) ? file.name : `pasted.${file.type.split('/')[1] || 'png'}`)
}

const deleteFile = async () => {
  try {
    // Delete local file
    if (props.tagSlot) await typedApi.clearTagImageSlot(props.tagSlot.tagId, props.tagSlot.slot)
    else await deleteLocalFile(props.imagePath)

    // Reset component
    src.value = ''
    dialogImageDeleting.value = false

    // Close dialog and emit event
    closeDialog()
    emit('edited')

    notificationsStore.setNotification({
      context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
      type: 'success',
      text: t('image.deleted')
    })

  } catch (error) {
    console.error('Error deleting file:', error)
    notificationsStore.setNotification({
      context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
      type: 'error',
      text: t('image.delete_failed')
    })
  }
}

const crop = async () => {
  if (!cropper.value) {
    notificationsStore.setNotification({
      context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
      type: 'error',
      text: t('image.cropper_not_initialized')
    })
    return
  }

  try {
    const cropResult = cropper.value.getResult()
    if (!cropResult || !cropResult.canvas) {
      throw new Error(t('image.no_canvas_result'))
    }

    const canvas = cropResult.canvas
    const imgBuffer = canvas.toDataURL().replace(/^data:image\/\w+;base64,/, '')

    const sizes = {
      width: props.minWidth,
      height: props.minHeight
    }

    let saved = true
    if (props.tagSlot) {
      try {
        await typedApi.setTagImageSlot(props.tagSlot.tagId, props.tagSlot.slot, {image: imgBuffer, source: 'upload'})
      } catch {
        saved = false
      }
    } else {
      const createResult = await createImage(imgBuffer, props.imagePath, sizes)
      saved = !(createResult.status === 202 || !createResult.status)
    }

    if (!saved) {
      notificationsStore.setNotification({
        context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
        type: 'error',
        title: t('image.generation'),
        text: t('image.cannot_crop')
      })
      return
    }

    notificationsStore.setNotification({
      context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
      type: 'success',
      text: t('image.cropped_saved')
    })

    const payload: ImageEditedPayload = {}
    if (isMainTagImagePath(props.imagePath)) {
      payload.extractedColor = extractColorFromCanvas(canvas)
    }

    closeDialog()
    emit('edited', payload)

  } catch (error) {
    console.error('Error cropping image:', error)
    const message = error instanceof Error ? error.message : String(error)
    notificationsStore.setNotification({
      context: [props.suggestQuery, props.tagSlot ? t(`tags.photos_slot_${props.tagSlot.slot}`) : props.imagePath.split(/[\\/]/).pop()],
      type: 'error',
      text: t('image.crop_failed', {message})
    })
  }
}

// Crop area tools. The cropper keeps the stencil's aspect ratio and stays
// inside the image on its own, so the transforms only describe the wanted size/position.
const centerTransform: CropperTransform = ({coordinates, imageSize}) => ({
  left: (imageSize.width - coordinates.width) / 2,
  top: (imageSize.height - coordinates.height) / 2,
})

const applyTransforms = (...transforms: CropperTransform[]) => {
  cropper.value?.setCoordinates(transforms)
}

const maximizeArea = () => applyTransforms(
  ({imageSize}) => ({width: imageSize.width, height: imageSize.height}),
  centerTransform,
)

const fitWidth = () => applyTransforms(
  ({coordinates, imageSize}) => ({
    width: imageSize.width,
    height: imageSize.width * coordinates.height / coordinates.width,
  }),
  centerTransform,
)

const fitHeight = () => applyTransforms(
  ({coordinates, imageSize}) => ({
    width: imageSize.height * coordinates.width / coordinates.height,
    height: imageSize.height,
  }),
  centerTransform,
)

const centerArea = () => applyTransforms(centerTransform)

const resetCropper = () => {
  void cropper.value?.reset()
}

const toolGroups = computed<CropperTool[][]>(() => [
  [
    {id: 'maximize', icon: 'mdi-arrow-expand-all', label: t('image.cropper.maximize'), action: maximizeArea},
    {id: 'fit-width', icon: 'mdi-arrow-expand-horizontal', label: t('image.cropper.fit_width'), action: fitWidth},
    {id: 'fit-height', icon: 'mdi-arrow-expand-vertical', label: t('image.cropper.fit_height'), action: fitHeight},
    {id: 'center', icon: 'mdi-image-filter-center-focus', label: t('image.cropper.center'), action: centerArea},
  ],
  [
    {id: 'zoom-in', icon: 'mdi-magnify-plus-outline', label: t('image.cropper.zoom_in'), action: () => cropper.value?.zoom(1.25)},
    {id: 'zoom-out', icon: 'mdi-magnify-minus-outline', label: t('image.cropper.zoom_out'), action: () => cropper.value?.zoom(0.8)},
  ],
  [
    {id: 'rotate-left', icon: 'mdi-rotate-left', label: t('image.cropper.rotate_left'), action: () => cropper.value?.rotate(-90)},
    {id: 'rotate-right', icon: 'mdi-rotate-right', label: t('image.cropper.rotate_right'), action: () => cropper.value?.rotate(90)},
    {id: 'flip-horizontal', icon: 'mdi-flip-horizontal', label: t('image.cropper.flip_horizontal'), action: () => cropper.value?.flip(true, false)},
    {id: 'flip-vertical', icon: 'mdi-flip-vertical', label: t('image.cropper.flip_vertical'), action: () => cropper.value?.flip(false, true)},
  ],
  [
    {id: 'reset', icon: 'mdi-restore', label: t('image.cropper.reset'), action: resetCropper},
  ],
])

const updateSize = ({coordinates}: { coordinates?: { width: number; height: number } }) => {
  if (coordinates) {
    width.value = Math.round(coordinates.width)
    height.value = Math.round(coordinates.height)
  }
}

const closeDialog = () => {
  emit('close')
  dialog.value = false
}

/** Opens the dialog for a parent that renders its own button (see `noActivator`). */
const open = () => {
  dialog.value = true
}

defineExpose({open})

// Lifecycle
onMounted(() => {
  document.addEventListener('paste', onPaste)
  void syncCropperSrc()
})

onBeforeUnmount(() => {
  document.removeEventListener('paste', onPaste)
  dragActive.value = false
  revokeCropperObjectUrl()
})

// Watchers
watch(() => props.image, () => {
  if (dialog.value) {
    void syncCropperSrc()
  }
})

watch(src, () => {
  cropperReady.value = false
})

watch(dialog, async (isOpen) => {
  if (!isOpen) {
    cropperReady.value = false
    revokeCropperObjectUrl()
    return
  }

  await syncCropperSrc()
  await nextTick()
})
</script>

<style scoped>
.image-drop-overlay {
  position: absolute;
  inset: 0;
  z-index: 10;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  border: 3px dashed rgb(var(--v-theme-primary));
  border-radius: inherit;
  background: rgba(var(--v-theme-surface), 0.92);
  color: rgb(var(--v-theme-primary));
}

.image-pick-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}

.image-pick-bar__hint {
  flex: 1 1 280px;
  min-width: 0;
}

.image-pick-bar__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.cropper-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  margin-top: 12px;
  padding: 40px 16px;
  color: rgba(var(--v-theme-on-surface), 0.55);
  text-align: center;
  cursor: pointer;
  transition: color 0.15s;
}

.cropper-empty:hover,
.cropper-empty:focus-visible {
  color: rgb(var(--v-theme-primary));
  outline: 0;
}

.cropper-card {
  margin-top: 12px;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 14px;
  background: #111;
}

.cropper-block {
  position: relative;
}

.cropper {
  width: 100%;
  height: clamp(260px, 52vh, 560px);
  background: #111;
  overflow: hidden;
}

.cropper-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 4px 12px;
  padding: 6px 10px;
  border-top: 1px solid rgba(255, 255, 255, 0.08);
  background: #111;
  color: rgba(255, 255, 255, 0.85);
}

.cropper-tools :deep(.v-btn:hover) {
  background: rgba(255, 255, 255, 0.1);
}

.cropper-tools__group {
  display: flex;
  align-items: center;
  gap: 2px;
}

.cropper-tools__group + .cropper-tools__group {
  padding-inline-start: 12px;
  border-inline-start: 1px solid rgba(255, 255, 255, 0.14);
}

.cropper-size {
  position: absolute;
  bottom: 10px;
  right: 10px;
  background: rgba(0, 0, 0, 0.7);
  color: white;
  padding: 5px 10px;
  border-radius: 4px;
  font-size: 12px;
  display: flex;
  align-items: center;
}
</style>
