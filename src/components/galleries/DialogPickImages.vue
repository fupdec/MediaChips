<template>
  <v-dialog
    :model-value="modelValue"
    :fullscreen="smAndDown"
    width="1000"
    scrollable
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="image-multiple"
        :header="tagId ? t('tags.photos_from_library_title') : t('galleries.pick_images')"
        :buttons="buttons"
        closable
        @close="emit('update:modelValue', false)"
      />
      <v-card-text class="pa-4">
        <v-text-field
          v-model="query"
          :placeholder="t('galleries.search_images')"
          prepend-inner-icon="mdi-magnify"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details
          clearable
          autofocus
          class="mb-4"
        />
        <v-switch
          v-if="tagId"
          v-model="onlyTagged"
          :label="t('tags.photos_from_library_tagged_only')"
          color="primary"
          density="compact"
          hide-details
          class="mb-2"
        />
        <div v-if="loaded && !items.length" class="text-medium-emphasis pa-6 text-center">
          {{ t('galleries.no_images') }}
        </div>
        <div class="pick-images__grid">
          <button
            v-for="item in items"
            :key="item.id"
            type="button"
            class="pick-images__item"
            :class="{
              'pick-images__item--selected': selected.has(item.id),
              'pick-images__item--taken': taken.has(item.id),
            }"
            :disabled="taken.has(item.id)"
            :title="formatDisplayPath(item.path)"
            :aria-pressed="selected.has(item.id)"
            @click="toggle(item.id)"
          >
            <v-img :src="thumbSrc(item.id)" :aspect-ratio="1" cover>
              <v-icon v-if="selected.has(item.id)" class="pick-images__check" color="primary" size="24">mdi-check-circle</v-icon>
            </v-img>
          </button>
        </div>
        <div v-if="items.length < total" class="d-flex justify-center mt-4">
          <v-btn variant="tonal" :loading="loading" @click="loadMore">{{ t('galleries.load_more') }}</v-btn>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'

const PAGE_SIZE = 60

const props = withDefaults(defineProps<{
  modelValue: boolean
  /** Images that cannot be picked again (already in the gallery). */
  exclude?: number[]
  /** Photos of a tag: start with the images that carry this tag (switchable). */
  tagId?: number
}>(), {exclude: () => [], tagId: undefined})

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  picked: [mediaIds: number[]]
}>()

const {t} = useI18n()
const appStore = useAppStore()
const {smAndDown} = useDisplay()

const items = ref<Array<{id: number; path: string}>>([])
const total = ref(0)
const query = ref('')
const loaded = ref(false)
const loading = ref(false)
const selected = ref(new Set<number>())
const onlyTagged = ref(true)
const taken = computed(() => new Set(props.exclude))
const buttons = computed(() => [{
  icon: 'plus',
  text: t('common.add_count', {count: selected.value.size}),
  color: 'success',
  variant: 'flat',
  disabled: !selected.value.size,
  action: confirm,
}])
let timer: ReturnType<typeof setTimeout> | null = null
let seq = 0

const thumbSrc = (id: number) => resolveMediaThumbDisplayUrl(appStore.mediaPath, 'images', id) ?? ''

async function fetchPage(offset: number) {
  const mine = ++seq
  loading.value = true
  try {
    const res = await typedApi.listGalleryCandidates({
      q: query.value.trim() || undefined,
      tagId: props.tagId && onlyTagged.value ? props.tagId : undefined,
      limit: PAGE_SIZE,
      offset,
    })
    if (mine !== seq) return
    items.value = offset ? [...items.value, ...res.data.items] : res.data.items
    total.value = res.data.total
  } catch (error) {
    if (mine === seq) {
      setNotification({
        type: 'error',
        title: t('common.error'),
        text: error instanceof Error ? error.message : t('common.unknown'),
      })
    }
  } finally {
    if (mine === seq) {
      loading.value = false
      loaded.value = true
    }
  }
}

const loadMore = () => fetchPage(items.value.length)

function toggle(id: number) {
  const next = new Set(selected.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  selected.value = next
}

function confirm() {
  emit('picked', [...selected.value])
  emit('update:modelValue', false)
}

watch(query, () => {
  if (timer) clearTimeout(timer)
  timer = setTimeout(() => fetchPage(0), 250)
})

watch(onlyTagged, () => fetchPage(0))

watch(() => props.modelValue, (open) => {
  if (!open) return
  selected.value = new Set()
  onlyTagged.value = true
  loaded.value = false
  void fetchPage(0)
}, {immediate: true})
</script>

<style scoped>
.pick-images__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 8px;
}

.pick-images__item {
  position: relative;
  padding: 0;
  border: 0;
  border-radius: 8px;
  overflow: hidden;
  background: none;
  cursor: pointer;
  outline: 2px solid transparent;
}

.pick-images__item--selected {
  outline-color: rgb(var(--v-theme-primary));
}

.pick-images__item--taken {
  opacity: 0.35;
  cursor: not-allowed;
}

.pick-images__check {
  position: absolute;
  top: 4px;
  right: 4px;
  background: rgb(var(--v-theme-surface));
  border-radius: 50%;
}
</style>
