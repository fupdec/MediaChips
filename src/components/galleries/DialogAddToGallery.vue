<template>
  <v-dialog model-value :fullscreen="smAndDown" scrollable width="600" @update:model-value="emit('close')">
    <v-card rounded="xl">
      <DialogHeader
        icon="image-album"
        :header="t('galleries.add_to_gallery')"
        :subheader="t('galleries.selected_count', {count: mediaIds.length}, mediaIds.length)"
        :buttons="buttons"
        closable
        @close="emit('close')"
      />
      <v-card-text class="pa-4">
        <v-text-field
          v-model="newTitle"
          :placeholder="t('galleries.new')"
          prepend-inner-icon="mdi-plus"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details
          class="mb-4"
          @keydown.enter="createAndAdd"
        />

        <v-text-field
          v-model="query"
          :placeholder="t('galleries.search')"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details
          clearable
          class="mb-2"
        />
        <div v-if="loaded && !items.length" class="text-medium-emphasis pa-4 text-center">
          {{ t('galleries.no_manual') }}
        </div>
        <v-list density="compact" class="bg-transparent">
          <v-list-item
            v-for="item in items"
            :key="item.id"
            :title="item.title"
            :subtitle="t('galleries.image_count', {count: item.imageCount}, item.imageCount)"
            :disabled="busy"
            @click="addTo(item)"
          >
            <template #prepend>
              <v-avatar rounded="lg" size="44" class="me-3">
                <v-img :src="coverSrc(item)" cover />
              </v-avatar>
            </template>
          </v-list-item>
        </v-list>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {getTagImagesPref} from '@/utils/galleryPrefs'
import type {GalleryListItem} from '@shared/galleries'

const props = defineProps<{
  mediaIds: number[]
}>()

const emit = defineEmits<{
  close: []
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const items = ref<GalleryListItem[]>([])
const query = ref('')
const newTitle = ref('')
const loaded = ref(false)
const busy = ref(false)
let timer: ReturnType<typeof setTimeout> | null = null
const buttons = computed(() => [{
  icon: 'plus',
  text: t('galleries.create'),
  color: 'success',
  variant: 'flat',
  disabled: !newTitle.value.trim(),
  loading: busy.value,
  action: createAndAdd,
}])

const coverSrc = (item: GalleryListItem) =>
  item.coverMediaId == null ? '' : (resolveMediaThumbDisplayUrl(appStore.mediaPath, 'images', item.coverMediaId) ?? '')

function notify(type: 'success' | 'error', text: string) {
  setNotification({type, title: type === 'error' ? t('common.error') : undefined, text})
}

async function load() {
  try {
    const res = await typedApi.listGalleries({kind: 'manual', q: query.value.trim() || undefined, limit: 100})
    items.value = res.data.items
  } catch (error) {
    notify('error', error instanceof Error ? error.message : t('common.unknown'))
  } finally {
    loaded.value = true
  }
}

async function addTo(item: GalleryListItem) {
  if (busy.value) return
  busy.value = true
  try {
    const res = await typedApi.addGalleryImages(item.id, props.mediaIds, getTagImagesPref())
    notify('success', t('galleries.added_to', {count: res.data.added, title: item.title}, res.data.added))
    emit('close')
  } catch (error) {
    notify('error', error instanceof Error ? error.message : t('common.unknown'))
  } finally {
    busy.value = false
  }
}

async function createAndAdd() {
  const title = newTitle.value.trim()
  if (!title || busy.value) return
  busy.value = true
  try {
    await typedApi.createGallery({title, mediaIds: props.mediaIds})
    notify('success', t('galleries.added_to', {count: props.mediaIds.length, title}, props.mediaIds.length))
    emit('close')
  } catch (error) {
    notify('error', error instanceof Error ? error.message : t('common.unknown'))
  } finally {
    busy.value = false
  }
}

watch(query, () => {
  if (timer) clearTimeout(timer)
  timer = setTimeout(load, 250)
})

onMounted(load)
</script>
