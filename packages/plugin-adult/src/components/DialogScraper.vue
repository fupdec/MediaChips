<template>
  <v-dialog
    v-show="dialogsStore.scraper.show"
    @update:model-value="dialogsStore.scraper.show = false"
    :model-value="dialogsStore.scraper.show"
    width="800"
    scrollable
  >
    <v-card rounded="xl">
      <DialogHeader @close="dialogsStore.scraper.show = false" icon="search-web" :header="t('actions.scrape_info')" closable/>

      <v-card-text class="pa-4">
        <form @submit.prevent="searchPerformer()">
          <div class="scraper-search">
            <v-select
              v-model="selectedGender"
              :items="genderOptions"
              item-title="title"
              item-value="value"
              :label="t('scraper.gender_filter')"
              :disabled="searchInProgress"
              hide-details
              density="compact"
              variant="outlined"
              rounded="lg"
            />

            <v-text-field
              v-model="query"
              @keydown.enter.stop.prevent="searchPerformer(1)"
              :disabled="searchInProgress"
              :loading="searchInProgress"
              :placeholder="t('scraper.performer_name_or_alias')"
              append-inner-icon="mdi-magnify"
              @click:append-inner="searchPerformer(1)"
              hide-details
              density="compact"
              variant="outlined"
              rounded="lg"
              autofocus
            />
          </div>
        </form>

        <v-alert
          v-if="searchError"
          type="error"
          variant="tonal"
          density="compact"
          closable
          class="my-4"
          @click:close="searchError = ''"
        >
          {{ searchError }}
        </v-alert>

        <v-pagination
          v-if="performers.length && (pagination.last_page ?? 0) > 1"
          v-model="pagination.current_page"
          @update:model-value="searchPerformer"
          :length="pagination.last_page ?? 1"
          density="compact"
          active-color="primary"
          class="my-4"
          rounded
        ></v-pagination>

        <v-row dense>
          <v-col cols="6" sm="3" md="2" v-for="i in performers" :key="i.id">
            <v-card
              @click="getInfo(i)"
              height="100%"
              variant="outlined"
              rounded="sm"
              class="scraper-result-card"
            >
              <v-img :src="i.face || getEmptyImg()" aspect-ratio="1" cover>
                <template #placeholder>
                  <div class="d-flex align-center justify-center fill-height">
                    <v-icon size="36" color="medium-emphasis">mdi-account</v-icon>
                  </div>
                </template>
              </v-img>
              <div class="px-2 py-1 text-body-2 font-weight-medium text-truncate" :title="i.name">
                {{ i.name }}
              </div>
            </v-card>
          </v-col>
        </v-row>

        <v-dialog v-model="dialogDataTransfer" max-width="1000px" scrollable>
          <v-card rounded="xl">
            <DialogHeader
              @close="dialogDataTransfer = false"
              :header="t('scraper.data_transfer', {name: selected.name ?? ''})"
              :buttons="buttons"
              closable
            ></DialogHeader>

            <v-card-text>
              <!-- ScraperDataTransfer компонент заменен на inline-разметку -->
              <ScraperDataTransfer
                :selected="selected as ScraperSelectedResult"
                :tag="dialogsStore.tagEditing.tag"
                :meta="dialogsStore.tagEditing.meta"
              ></ScraperDataTransfer>
            </v-card-text>
          </v-card>
        </v-dialog>

        <v-pagination
          v-if="performers.length && (pagination.last_page ?? 0) > 1"
          v-model="pagination.current_page"
          @update:model-value="searchPerformer"
          :length="pagination.last_page ?? 1"
          density="compact"
          active-color="primary"
          class="my-4"
          rounded
        ></v-pagination>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {ref, computed, onMounted} from 'vue'
import {useI18n} from 'vue-i18n'
import {searchScraperPerformers} from '../services/scraperApi'
import {useScraperStore} from '../stores/scraper'
import {useDialogsStore} from '@/stores/dialogs'
import {useSettingsStore} from '@/stores/settings'
import {setOption} from '@/services/settingsService'
import {
  SCRAPER_PERFORMER_GENDER_ANY,
  SCRAPER_PERFORMER_GENDER_OPTIONS,
  normalizeScraperPerformerGender,
} from '../utils/scraperPerformerGender'

import DialogHeader from "@/components/elements/DialogHeader.vue"

import ScraperDataTransfer from "./scraper/ScraperDataTransfer.vue"
import {useEventBus} from "@/utils/eventBus"
import type { ScraperSelectedResult } from '../types/scraper'

interface ScraperPerformer {
  id?: number
  name?: string
  face?: string
  [key: string]: unknown
}

interface ScraperPagination {
  last_page?: number
  current_page?: number
  [key: string]: unknown
}

interface DialogHeaderButton {
  icon?: string
  text?: string
  color?: string
  outlined?: boolean
  action?: () => void | Promise<void>
}

const scraperStore = useScraperStore()
const dialogsStore = useDialogsStore()
const settingsStore = useSettingsStore()
const eventBus = useEventBus()
const {t} = useI18n()

const searchInProgress = ref(false)
const searchError = ref('')
const dialogDataTransfer = ref(false)
const performers = ref<ScraperPerformer[]>([])
const pagination = ref<ScraperPagination>({})
const selected = ref<ScraperPerformer>({})
const buttons = computed((): DialogHeaderButton[] => [
  {
    icon: 'check',
    text: t('common.apply'),
    color: 'success',
    outlined: false,
    action: transferScrapedInfo,
  }
])

const genderOptions = computed(() => [
  {value: SCRAPER_PERFORMER_GENDER_ANY, title: t('scraper.gender_any')},
  ...SCRAPER_PERFORMER_GENDER_OPTIONS.map((option) => ({
    value: option.value,
    title: t(`scraper.genders.${option.i18nKey}`),
  })),
])

const selectedGender = computed({
  get: () => normalizeScraperPerformerGender(settingsStore.scraperPerformerGender),
  set: (value: string) => {
    const next = normalizeScraperPerformerGender(value)
    settingsStore.scraperPerformerGender = next
    setOption(next, 'scraperPerformerGender')
    void searchPerformer(1)
  },
})

const query = computed({
  get: () => scraperStore.query,
  set: (value) => {
    scraperStore.query = value
  }
})

async function searchPerformer(page = 1) {
  searchInProgress.value = true
  searchError.value = ''
  try {
    const result = await scraperStore.searchPerformer({
      page: page,
    })
    performers.value = result?.data || []
    pagination.value = (result as { meta?: ScraperPagination })?.meta || {}
  } catch (error) {
    performers.value = []
    pagination.value = {}
    console.error('searchPerformer error', error)
    searchError.value = error instanceof Error ? error.message : 'Performer search failed'
  } finally {
    searchInProgress.value = false
  }
}

async function getInfo(performer: ScraperPerformer) {
  if (searchInProgress.value) return
  searchInProgress.value = true
  searchError.value = ''
  try {
    const identifier = String(performer.id || performer.slug || '')
    const result = identifier ? await searchScraperPerformers({performerId: identifier}) : null
    selected.value = {...performer, ...result?.data?.[0]}
    dialogDataTransfer.value = true
  } catch (error) {
    searchError.value = error instanceof Error ? error.message : 'Performer search failed'
  } finally {
    searchInProgress.value = false
  }
}

function getEmptyImg() {
  return '/images/unavailable.png'
}

function transferScrapedInfo() {
  dialogsStore.scraper.show = false
  eventBus.emit('transferScrapedInfo')
}

onMounted(() => {
  searchPerformer(1)
})
</script>

<style scoped>
.scraper-search {
  display: grid;
  grid-template-columns: minmax(10rem, 12rem) minmax(0, 1fr);
  gap: 8px;
  margin-bottom: 12px;
}

@media (max-width: 480px) {
  .scraper-search {
    grid-template-columns: minmax(0, 1fr);
  }
}

.scraper-result-card {
  cursor: pointer;
  overflow: hidden;
  border-color: rgba(var(--v-border-color), var(--v-border-opacity));
  transition: border-color 0.15s ease, background-color 0.15s ease;
}

.scraper-result-card:hover,
.scraper-result-card:focus-visible {
  border-color: rgb(var(--v-theme-primary));
  background-color: rgba(var(--v-theme-primary), 0.06);
}
</style>
