<template>
  <v-dialog
    :model-value="modelValue"
    width="800"
    scrollable
    :persistent="picking"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="image-search-outline"
        :header="t('openverse.title')"
        :close-disabled="picking"
        closable
        @close="emit('update:modelValue', false)"
      />
      <v-card-text class="pa-4">
        <form @submit.prevent="search(1)">
          <v-text-field
            v-model="query"
            :placeholder="t('openverse.query')"
            :disabled="loading || picking"
            :loading="loading"
            :aria-label="t('openverse.query')"
            maxlength="200"
            append-inner-icon="mdi-magnify"
            hide-details
            density="compact"
            variant="outlined"
            rounded="lg"
            autofocus
            @click:append-inner="search(1)"
          />
        </form>
        <div class="openverse-note text-caption text-medium-emphasis">
          <v-icon icon="mdi-information-outline" size="14" />
          <span>{{ t('openverse.notice') }}</span>
        </div>

        <v-progress-linear v-if="picking" indeterminate color="primary" rounded class="my-3" />
        <v-alert
          v-if="failed"
          type="warning"
          variant="tonal"
          density="compact"
          rounded="lg"
          closable
          class="my-4"
          @click:close="failed = false"
        >{{ t('openverse.failed') }}</v-alert>

        <div v-if="loading" class="openverse-grid mt-4" aria-busy="true">
          <v-skeleton-loader v-for="index in 8" :key="index" type="image, text" rounded="lg" />
        </div>
        <div v-else-if="searched && !results.length" class="openverse-empty text-medium-emphasis">
          <v-icon icon="mdi-image-search-outline" size="36" />
          <span class="text-body-2">{{ t('openverse.empty') }}</span>
        </div>
        <div v-else-if="results.length" class="openverse-grid mt-4">
          <v-card v-for="item in results" :key="item.id" variant="outlined" rounded="lg" class="openverse-result">
            <v-img
              :src="failedThumbs.has(item.id) && item.fallbackThumbnail ? item.fallbackThumbnail : item.thumbnail"
              :alt="item.title"
              :aspect-ratio="1"
              cover
              referrerpolicy="no-referrer"
              @error="markThumbFailed(item.id)"
            >
              <template #placeholder>
                <div class="d-flex align-center justify-center fill-height">
                  <v-icon icon="mdi-image-outline" size="32" color="medium-emphasis" />
                </div>
              </template>
            </v-img>
            <div class="openverse-result__details">
              <div class="text-body-2 font-weight-medium text-truncate" :title="item.title">{{ item.title }}</div>
              <PhotoAttribution :value="item.attribution" compact />
            </div>
            <v-btn
              class="ma-2 mt-0"
              color="primary"
              size="small"
              variant="tonal"
              rounded="lg"
              prepend-icon="mdi-download-outline"
              :disabled="picking"
              @click="pick(item)"
            >{{ t('openverse.import') }}</v-btn>
          </v-card>
        </div>
        <div v-if="page > 1 || hasNext" class="d-flex justify-center ga-2 mt-4">
          <v-btn size="small" variant="text" prepend-icon="mdi-chevron-left" :disabled="loading || picking || page <= 1" @click="search(page - 1)">{{ t('openverse.previous') }}</v-btn>
          <v-btn size="small" variant="text" append-icon="mdi-chevron-right" :disabled="loading || picking || !hasNext" @click="search(page + 1)">{{ t('openverse.next') }}</v-btn>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>
<script setup lang="ts">
import {ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import PhotoAttribution from './PhotoAttribution.vue'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import type {OpenverseImage, TagPhoto} from '@shared/tagPhotos'
const props = defineProps<{modelValue: boolean; tagId: number; initialQuery?: string}>()
const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  imported: [photo: TagPhoto]
}>()
const {t} = useI18n()
const query = ref('')
const results = ref<OpenverseImage[]>([])
/** Previews Openverse could not serve (often Wikimedia, HTTP 424): shown from the source instead. */
const failedThumbs = ref(new Set<string>())
const markThumbFailed = (id: string) => {
  if (!failedThumbs.value.has(id)) failedThumbs.value = new Set(failedThumbs.value).add(id)
}
const page = ref(1)
const hasNext = ref(false)
const loading = ref(false)
const picking = ref(false)
const failed = ref(false)
const searched = ref(false)
let generation = 0
let submittedQuery = ''
watch(() => props.modelValue, (open) => {
  generation++
  if (open) {
    loading.value = false
    failed.value = false
    query.value = (props.initialQuery || '').slice(0, 200)
    results.value = []
    hasNext.value = false
    searched.value = false
    if (query.value.trim()) void search(1)
  }
})
async function search(nextPage: number) {
  if (!query.value.trim() || picking.value) return
  const current = ++generation
  if (nextPage === 1) submittedQuery = query.value.trim()
  loading.value = true
  failed.value = false
  try {
    const {data} = await typedApi.searchOpenverseImages(submittedQuery, nextPage)
    if (current !== generation) return
    results.value = data.results
    hasNext.value = data.hasNext
    page.value = nextPage
    searched.value = true
  } catch {
    if (current === generation) failed.value = true
  } finally {
    if (current === generation) loading.value = false
  }
}
async function pick(item: OpenverseImage) {
  if (picking.value) return
  picking.value = true
  failed.value = false
  try {
    const {data} = await typedApi.importOpenverseImage(props.tagId, item.id)
    emit('imported', data.photo)
    emit('update:modelValue', false)
  } catch (error) {
    // A notification stays visible above the dialog; an alert at the top of a scrolled grid may not be.
    const data = (error as {response?: {data?: {message?: string; code?: string}}})?.response?.data
    const text = data?.code === 'duplicate' ? t('tags.photos_duplicate') : data?.message
    setNotification({type: 'error', title: t('common.error'), text: text || t('openverse.failed')})
  } finally { picking.value = false }
}
</script>
<style scoped>
.openverse-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 10px;
  line-height: 1.5;
}

.openverse-note .v-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.openverse-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
}

.openverse-result {
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border-color: rgba(var(--v-theme-on-surface), 0.12);
  transition: border-color 0.15s;
}

.openverse-result:hover {
  border-color: rgba(var(--v-theme-primary), 0.5);
}

.openverse-result__details {
  flex: 1;
  min-width: 0;
  padding: 8px;
}

.openverse-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  min-height: 200px;
}

@media (max-width: 600px) {
  .openverse-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
}
</style>
