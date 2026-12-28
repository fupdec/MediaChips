<template>
  <v-dialog v-model="open" width="880" scrollable :z-index="2700">
    <v-card rounded="xl">
      <DialogHeader
        icon="image-search-outline"
        :header="t('image.suggest_header', {query})"
        closable
        @close="open = false"
      />
      <v-card-text class="pa-4">
        <div v-if="loading" class="suggest-state">
          <v-progress-circular indeterminate color="primary" />
        </div>
        <v-alert v-else-if="failed" type="warning" variant="tonal" density="compact" rounded="lg">
          {{ t('image.suggest_failed') }}
        </v-alert>
        <v-alert v-else-if="!candidates.length" type="info" variant="tonal" density="compact" rounded="lg">
          {{ t('image.suggest_empty') }}
        </v-alert>
        <div v-else class="suggest-grid">
          <button
            v-for="item in candidates"
            :key="item.id"
            type="button"
            class="suggest-grid__cell"
            :disabled="picking"
            :aria-label="item.title"
            v-tooltip:top="item.title"
            @click="pick(item)"
          >
            <div v-if="item.sprite" class="suggest-grid__img" :style="item.sprite" />
            <img v-else class="suggest-grid__img" :src="item.thumb" alt="" loading="lazy" />
          </button>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import path from 'path-browserify'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {isImageMediaType, isVideoMediaType} from '@/utils/mediaType'
import {buildGridSpriteBackgroundStyle} from '@/utils/gridSprite'
import {resolveGridSpriteDisplayUrl, resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {TAG_SUGGESTION_LIMIT, gridTileRect} from '@/utils/tagImageSuggestions'

interface Candidate {
  id: number
  title: string
  isImage: boolean
  originalPath: string
  tileIndex: number | null
  thumb: string
  sprite: Record<string, string> | null
}

const props = defineProps<{modelValue: boolean; query: string}>()
const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  pick: [blob: Blob, name: string]
}>()

const {t} = useI18n()
const app = useAppStore()
const settings = useSettingsStore()

const open = ref(props.modelValue)
const loading = ref(false)
const failed = ref(false)
const picking = ref(false)
const candidates = ref<Candidate[]>([])
let requestId = 0

watch(() => props.modelValue, (value) => { open.value = value })
watch(open, (value) => {
  emit('update:modelValue', value)
  if (value) void load()
})

async function load() {
  const current = ++requestId
  loading.value = true
  failed.value = false
  candidates.value = []
  try {
    const search = await typedApi.semanticSearch({
      query: props.query,
      limit: TAG_SUGGESTION_LIMIT * 3,
      locale: settings.locale || 'en',
    })
    if (current !== requestId) return
    if (search.data?.error) {
      failed.value = true
      return
    }
    const tiles = new Map<number, number>()
    for (const hit of search.data?.hits ?? []) {
      const tile = Number(hit?.tileIndex)
      if (Number.isFinite(tile) && tile >= 0) tiles.set(Number(hit.id), tile)
    }
    const ids = (search.data?.ids ?? []).map(Number).filter((id) => id > 0)
    if (!ids.length) return

    const basics = await typedApi.getMediaBasics({ids})
    if (current !== requestId) return
    const byId = new Map((basics.data.items ?? []).map((item) => [Number(item.id), item] as const))

    const out: Candidate[] = []
    for (const id of ids) {
      const item = byId.get(id)
      if (!item?.path) continue
      const type = app.mediaTypes.find((entry) => entry.id === Number(item.mediaTypeId))
      const isImage = isImageMediaType(type)
      if (!isImage && !isVideoMediaType(type)) continue
      const tileIndex = isImage ? null : (tiles.get(id) ?? null)
      const sheet = !isImage && tileIndex != null ? resolveGridSpriteDisplayUrl(app.mediaPath, id) : null
      out.push({
        id,
        title: String(item.title || item.name || path.basename(formatDisplayPath(String(item.path)))),
        isImage,
        originalPath: String(item.path),
        tileIndex,
        thumb: resolveMediaThumbDisplayUrl(app.mediaPath, isImage ? 'images' : 'videos', id, 'thumbs', {maxEdge: 480}) || '',
        sprite: sheet ? buildGridSpriteBackgroundStyle(sheet, tileIndex as number) : null,
      })
      if (out.length >= TAG_SUGGESTION_LIMIT) break
    }
    candidates.value = out
  } catch (error) {
    console.error('Tag image suggestions failed:', error)
    if (current === requestId) failed.value = true
  } finally {
    if (current === requestId) loading.value = false
  }
}

const decode = (blob: Blob) => new Promise<HTMLImageElement>((resolve, reject) => {
  const url = URL.createObjectURL(blob)
  const img = new Image()
  img.onload = () => { URL.revokeObjectURL(url); resolve(img) }
  img.onerror = () => { URL.revokeObjectURL(url); reject(new Error('decode failed')) }
  img.src = url
})

/** The exact frame that matched: crops its tile out of the 3×3 contact sheet. */
async function cropGridTile(item: Candidate): Promise<Blob | null> {
  const sheetPath = path.join(app.mediaPath, 'videos', 'grids', `${item.id}.jpg`)
  const img = await decode((await typedApi.getFileBlob({url: sheetPath})).data)
  const rect = gridTileRect(img.naturalWidth, img.naturalHeight, item.tileIndex)
  if (!rect) return null
  const canvas = document.createElement('canvas')
  canvas.width = rect.width
  canvas.height = rect.height
  canvas.getContext('2d')?.drawImage(img, rect.x, rect.y, rect.width, rect.height, 0, 0, rect.width, rect.height)
  return new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.92))
}

async function pick(item: Candidate) {
  picking.value = true
  try {
    let blob: Blob | null = null
    let name = `${item.id}.jpg`
    if (item.isImage) {
      blob = (await typedApi.getFileBlob({url: item.originalPath})).data
      name = path.basename(item.originalPath)
    } else if (item.tileIndex != null) {
      blob = await cropGridTile(item).catch(() => null)
    }
    if (!blob) {
      const thumbPath = path.join(app.mediaPath, item.isImage ? 'images' : 'videos', 'thumbs', `${item.id}.jpg`)
      blob = (await typedApi.getFileBlob({url: thumbPath})).data
    }
    emit('pick', blob, name)
    open.value = false
  } catch (error) {
    console.error('Tag image suggestion pick failed:', error)
    failed.value = true
    candidates.value = []
  } finally {
    picking.value = false
  }
}
</script>

<style scoped>
.suggest-state {
  display: flex;
  justify-content: center;
  padding: 48px 0;
}

.suggest-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 8px;
}

.suggest-grid__cell {
  padding: 0;
  border: 2px solid transparent;
  border-radius: 10px;
  overflow: hidden;
  cursor: pointer;
  background: rgb(var(--v-theme-surface-variant));
  aspect-ratio: 16 / 10;
}

.suggest-grid__cell:hover:not(:disabled),
.suggest-grid__cell:focus-visible {
  border-color: rgb(var(--v-theme-primary));
  outline: none;
}

.suggest-grid__img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

/* Sprite tiles are 16:9 frames; stretch the 3x3 sheet over the cell like the card previews do. */
div.suggest-grid__img {
  background-size: 300% 300% !important;
}
</style>
