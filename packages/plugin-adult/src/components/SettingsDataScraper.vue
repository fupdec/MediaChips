<template>
  <div class="scraper-settings plugin-scraper-settings mx-4">
    <settings-category-divider
      :title="t('settings_labels.library.data_scraper')"
      icon="search-web"
    >
      <template #actions>
        <v-spacer/>
        <button-documentation id="data_scraper"/>
      </template>
    </settings-category-divider>

    <v-alert
      class="mb-6"
      type="info"
      variant="tonal"
      density="comfortable"
      rounded="lg"
    >
      <div class="d-flex flex-wrap align-center justify-space-between ga-3">
        <div class="text-body-2">{{ t('adult_onboarding.intro') }}</div>
        <v-btn
          color="primary"
          rounded
          size="small"
          variant="flat"
          prepend-icon="mdi-shield-search"
          @click="openAdultOnboarding"
        >
          {{ t('adult_onboarding.open_guide') }}
        </v-btn>
      </div>
    </v-alert>

    <div class="plugin-scraper-settings__grid">
      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-1">
          {{ t('camgirlfinder.title') }}
        </div>
        <div class="text-body-2 text-medium-emphasis mb-2">
          {{ t('camgirlfinder.hint') }}
        </div>
        <div class="text-body-2 text-medium-emphasis">
          <a
            href="https://api.camgirlfinder.to/"
            target="_blank"
            rel="noopener noreferrer"
          >api.camgirlfinder.to</a>
        </div>
      </section>

      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-1">
          {{ t('settings_labels.tools.tpdb_api_key') }}
        </div>
        <div class="text-body-2 text-medium-emphasis mb-4">
          <i18n-t keypath="settings_labels.tools.tpdb_api_key_hint" tag="span">
            <template #site>
              <a
                href="https://theporndb.net/user/api-tokens"
                target="_blank"
                rel="noopener noreferrer"
              >theporndb.net</a>
            </template>
          </i18n-t>
        </div>

        <v-text-field
          density="compact"
          v-model="tpdbApiKey"
          @blur="saveTpdbApiKey"
          :type="showTpdbApiKey ? 'text' : 'password'"
          :append-inner-icon="showTpdbApiKey ? 'mdi-eye' : 'mdi-eye-off'"
          @click:append-inner="showTpdbApiKey = !showTpdbApiKey"
          :placeholder="t('settings_labels.tools.tpdb_api_key_placeholder')"
          autocomplete="off"
          rounded
          variant="outlined"
          hide-details
          class="scraper-field"
        />
      </section>

      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-1">
          {{ t('settings_labels.tools.scene_scraper') }}
        </div>
        <div class="text-body-2 text-medium-emphasis mb-4">
          {{ t('settings_labels.tools.scene_scraper_hint') }}
        </div>

        <v-autocomplete
          density="compact"
          v-model="selectedVideoMediaType"
          :items="videoMediaTypes"
          item-value="id"
          item-title="name"
          :label="t('settings_labels.tools.video_media_type')"
          :placeholder="t('settings_labels.tools.select_video_media_type')"
          return-object
          variant="outlined"
          rounded
          hide-details
          class="scraper-field mb-4"
        >
          <template #selection="{ item }">
            <v-icon start>mdi-{{ item.raw.icon || 'video' }}</v-icon>
            <span>{{ item.raw.name }}</span>
          </template>
          <template #item="{ item, props }">
            <v-list-item v-bind="props">
              <template #title>
                <v-icon start>mdi-{{ item.raw.icon || 'video' }}</v-icon>
                <span>{{ item.raw.name }}</span>
              </template>
            </v-list-item>
          </template>
        </v-autocomplete>

        <div class="d-flex flex-wrap ga-2 mb-4">
          <v-btn
            :disabled="!selectedVideoMediaType"
            color="primary"
            rounded
            variant="flat"
          >
            <DialogSceneScraperConfig
              v-if="selectedVideoMediaType"
              :key="`scene-scraper-${selectedVideoMediaType.id}`"
              :media-type-id="selectedVideoMediaType.id"
              @created="onSceneFieldsCreated"
            />
            <v-icon start>mdi-tune</v-icon>
            {{ t('settings_labels.tools.configure_scene_scraper') }}
          </v-btn>

          <v-btn
            :disabled="!selectedVideoMediaType || sceneScraperStore.autoScrapeInProgress || allVideosCount === 0"
            color="primary"
            rounded
            variant="tonal"
            @click="confirmScrapeAllScenes"
          >
            <v-icon start>mdi-cloud-download</v-icon>
            {{ t('settings_labels.tools.scrape_all_scenes', { count: allVideosCount }) }}
          </v-btn>

          <v-btn
            :disabled="!selectedVideoMediaType || sceneScraperStore.autoScrapeInProgress || unidentifiedCount === 0"
            color="primary"
            rounded
            variant="tonal"
            @click="confirmIdentifyUnidentified"
          >
            <v-icon start>mdi-database-search-outline</v-icon>
            {{ t('settings_labels.tools.identify_unidentified', { count: unidentifiedCount }) }}
          </v-btn>
        </div>
      </section>


      <section class="plugin-scraper-settings__block">
        <SceneIdentificationStats
          ref="identificationStats"
          :media-type-id="selectedVideoMediaType?.id ?? null"
        />
      </section>

      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-4">
          {{ t('settings_labels.tools.scene_group_automation') }}
        </div>
        <settings-switch
          :title="t('settings_labels.tools.scene_auto_apply')"
          :hint="t('settings_labels.tools.scene_auto_apply_hint')"
          option="sceneAutoApplyOnExactMatch"
          icon-text="flash-auto"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_auto_apply_text')"
          :hint="t('settings_labels.tools.scene_auto_apply_text_hint')"
          option="sceneAutoApplyTextMatches"
          icon-text="text-search-variant"
          class="mt-2"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_auto_identify_new')"
          :hint="t('settings_labels.tools.scene_auto_identify_new_hint')"
          option="sceneAutoIdentifyNewMedia"
          icon-text="database-sync-outline"
          class="mt-2"
        />
      </section>

      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-4">
          {{ t('settings_labels.tools.scene_group_apply') }}
        </div>
        <settings-switch
          :title="t('settings_labels.tools.scene_auto_apply_only_empty')"
          :hint="t('settings_labels.tools.scene_auto_apply_only_empty_hint')"
          option="sceneAutoApplyOnlyEmpty"
          icon-text="shield-check-outline"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_auto_apply_poster')"
          :hint="t('settings_labels.tools.scene_auto_apply_poster_hint')"
          option="sceneAutoApplyPoster"
          icon-text="image-outline"
          class="mt-2"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_performer_enrich')"
          :hint="t('settings_labels.tools.scene_performer_enrich_hint')"
          option="scenePerformerEnrich"
          icon-text="account-details-outline"
          class="mt-2"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_studio_enrich')"
          :hint="t('settings_labels.tools.scene_studio_enrich_hint')"
          option="sceneStudioEnrich"
          icon-text="domain"
          class="mt-2"
        />

        <settings-switch
          :title="t('settings_labels.tools.scene_import_markers')"
          :hint="t('settings_labels.tools.scene_import_markers_hint')"
          option="sceneScraperImportMarkers"
          icon-text="bookmark-multiple-outline"
          class="mt-2"
        />

        <v-autocomplete
          density="compact"
          v-if="settingsStore.sceneScraperImportMarkers === '1'"
          v-model="selected_marker_meta"
          @update:model-value="onMarkerMetaSelected"
          :items="marker_meta_options"
          item-value="id"
          item-title="name"
          :label="t('settings_labels.tools.scene_marker_meta')"
          :placeholder="t('settings_labels.tools.select_marker_meta')"
          :hint="t('settings_labels.tools.scene_marker_meta_hint')"
          persistent-hint
          return-object
          variant="outlined"
          rounded
          clearable
          class="scraper-field mt-4"
        >
          <template #selection="{ item }">
            <v-icon start>mdi-{{ item.raw.icon || 'tag' }}</v-icon>
            <span>{{ item.raw.name }}</span>
          </template>
          <template #item="{ item, props }">
            <v-list-item v-bind="props">
              <template #title>
                <v-icon start>mdi-{{ item.raw.icon || 'tag' }}</v-icon>
                <span>{{ item.raw.name }}</span>
              </template>
            </v-list-item>
          </template>
        </v-autocomplete>
      </section>


      <section class="plugin-scraper-settings__block">
        <div class="text-subtitle-1 font-weight-medium mb-1">
          {{ t('settings_labels.tools.performer_scraper') }}
        </div>
        <div class="text-body-2 text-medium-emphasis mb-4">
          {{ t('settings_labels.tools.data_scraper_hint') }}
        </div>

        <v-autocomplete
          density="compact"
          v-model="selected_meta"
          @update:model-value="onPerformerMetaSelected"
          :items="meta_tags"
          item-value="id"
          item-title="name"
          :label="t('settings_labels.tools.performers_meta')"
          :placeholder="t('settings_labels.tools.select_meta')"
          return-object
          variant="outlined"
          rounded
          hide-details
          class="scraper-field mb-4"
        >
          <template #selection="{ item }">
            <v-icon start>mdi-{{ item.raw.icon }}</v-icon>
            <span>{{ item.raw.name }}</span>
          </template>
          <template #item="{ item, props }">
            <v-list-item v-bind="props">
              <template #title>
                <v-icon start>mdi-{{ item.raw.icon }}</v-icon>
                <span>{{ item.raw.name }}</span>
              </template>
            </v-list-item>
          </template>
        </v-autocomplete>

        <v-select
          density="compact"
          v-model="selectedPerformerGender"
          :items="performerGenderOptions"
          item-title="title"
          item-value="value"
          :label="t('settings_labels.tools.performer_gender')"
          :hint="t('settings_labels.tools.performer_gender_hint')"
          persistent-hint
          variant="outlined"
          rounded
          class="scraper-field mb-4"
        />

        <div class="d-flex flex-wrap ga-2">
          <v-btn
            color="primary"
            rounded
            variant="flat"
          >
            <DialogScraperConfig
              :key="`performer-scraper-${selected_meta?.id || 'new'}`"
              :meta="selected_meta || null"
              :media-type-id="selectedVideoMediaType?.id || null"
              @created="onPerformerFieldsCreated"
            />
            <v-icon start>mdi-tune</v-icon>
            {{ t('settings_labels.tools.configure_scraper') }}
          </v-btn>

          <v-btn
            :disabled="!selected_meta || scraperStore.autoScrapeInProgress || allTagsCount === 0"
            color="primary"
            rounded
            variant="tonal"
            @click="confirmScrapeAll"
          >
            <v-icon start>mdi-cloud-download</v-icon>
            {{ t('settings_labels.tools.scrape_all_tags', { count: allTagsCount }) }}
          </v-btn>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, watch, defineAsyncComponent} from "vue"
import {useI18n} from "vue-i18n"
import {useRoute} from "vue-router"
import {useAppStore} from "@/stores/app"
import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {typedApi} from "@/services/typedApi"
import sortBy from 'lodash/sortBy'
import ButtonDocumentation from "@/components/ui/ButtonDocumentation.vue"
import SettingsCategoryDivider from "@/components/ui/SettingsCategoryDivider.vue"
import SettingsSwitch from "@/components/ui/SettingsSwitch.vue"
import {useSettingsStore} from "@/stores/settings"
import {confirmWithDialog} from '@/services/modelDownloadConsent'
import {setOption} from '@/services/settingsService'
import {useScraperStore} from "../stores/scraper"
import {useSceneScraperStore} from "../stores/sceneScraper"
import {useAutoScrapeBatch} from "../composables/useAutoScrapeBatch"
import {useAutoSceneScrapeBatch, getAllVideoMediaForType} from "../composables/useAutoSceneScrapeBatch"
import {fetchUnidentifiedMediaIds} from "../services/sceneIdentifications"
import SceneIdentificationStats from "./scraper/SceneIdentificationStats.vue"
import {openAdultOnboarding} from "@/composable/useAdultOnboarding"
import {getAllTagsForMeta} from "@/utils/resolveSelectedTags"
import {isVideoMediaType} from "@/utils/mediaType"
import {readTpdbApiKeyForUi} from '../utils/adultSetupCoach'
import {readGlobalConfigString} from '@shared/appGlobalConfig'
import {
  SCRAPER_PERFORMER_GENDER_ANY,
  SCRAPER_PERFORMER_GENDER_OPTIONS,
  normalizeScraperPerformerGender,
} from "../utils/scraperPerformerGender"
import type { Meta } from '@/types/stores'
import type { MediaType } from '@/types/media'

const DialogScraperConfig = defineAsyncComponent(() =>
  import("./DialogScraperConfig.vue")
)

const DialogSceneScraperConfig = defineAsyncComponent(() =>
  import("./DialogSceneScraperConfig.vue")
)

const store = useAppStore()
const settingsStore = useSettingsStore()
const scraperStore = useScraperStore()
const sceneScraperStore = useSceneScraperStore()
const route = useRoute()
const { runForAll } = useAutoScrapeBatch()
const { runForAll: runSceneScrapeForAll, runForUnidentified } = useAutoSceneScrapeBatch()
const {t} = useI18n()

const selected_meta = ref<Meta | undefined>(undefined)
const selectedVideoMediaType = ref<MediaType | undefined>(undefined)
const selected_marker_meta = ref<Meta | undefined>(undefined)
const tpdbApiKey = ref('')
const showTpdbApiKey = ref(false)

const performerGenderOptions = computed(() => [
  {value: SCRAPER_PERFORMER_GENDER_ANY, title: t('scraper.gender_any')},
  ...SCRAPER_PERFORMER_GENDER_OPTIONS.map((option) => ({
    value: option.value,
    title: t(`scraper.genders.${option.i18nKey}`),
  })),
])

const selectedPerformerGender = computed({
  get: () => normalizeScraperPerformerGender(settingsStore.scraperPerformerGender),
  set: (value: string) => {
    const next = normalizeScraperPerformerGender(value)
    settingsStore.scraperPerformerGender = next
    setOption(next, 'scraperPerformerGender')
  },
})

function saveTpdbApiKey() {
  setOption(tpdbApiKey.value, 'tpdbApiKey')
}

const meta_tags = computed(() => {
  const metas = store.meta?.filter(i => i.type === "array") || []
  return sortBy(metas, "name")
})

const marker_meta_options = computed(() => {
  const metas = store.meta?.filter(i => i.type === 'array') || []
  return sortBy(metas, 'name')
})

const videoMediaTypes = computed(() => {
  const types = store.mediaTypes?.filter((item) => isVideoMediaType(item)) || []
  return sortBy(types, "name")
})

const allTagsCount = computed(() => {
  if (!selected_meta.value) return 0
  return getAllTagsForMeta(selected_meta.value.id).length
})

const allVideosCount = ref(0)
const unidentifiedCount = ref(0)
const identificationStats = ref<InstanceType<typeof SceneIdentificationStats> | null>(null)

async function refreshUnidentifiedCount() {
  if (!selectedVideoMediaType.value?.id) {
    unidentifiedCount.value = 0
    return
  }

  try {
    unidentifiedCount.value = (await fetchUnidentifiedMediaIds(selectedVideoMediaType.value.id)).length
  } catch {
    // The button simply stays disabled when the server cannot answer.
    unidentifiedCount.value = 0
  }
}

async function refreshAllVideosCount() {
  if (!selectedVideoMediaType.value?.id) {
    allVideosCount.value = 0
    return
  }

  const response = await getAllVideoMediaForType(selectedVideoMediaType.value.id)
  allVideosCount.value = response.length
}

async function onPerformerMetaSelected(meta: Meta | null | undefined) {
  selected_meta.value = meta || undefined
  if (!meta) return
  await updateSettings(meta)
}

async function onPerformerFieldsCreated(meta: Meta) {
  selected_meta.value = meta
  await updateSettings(meta)
}

function onSceneFieldsCreated() {
  void reloadMetaCatalog()
}

function syncSelectedMarkerMeta() {
  const markerMetaId = Number(settingsStore.sceneScraperMarkerMetaId)
  if (!markerMetaId) {
    selected_marker_meta.value = undefined
    return
  }

  selected_marker_meta.value = marker_meta_options.value.find(
    (item) => item.id === markerMetaId,
  ) || selected_marker_meta.value
}

function onMarkerMetaSelected(meta: Meta | null | undefined) {
  selected_marker_meta.value = meta || undefined
  setOption(meta?.id ? String(meta.id) : '', 'sceneScraperMarkerMetaId')
}

async function confirmScrapeAll() {
  if (!selected_meta.value || allTagsCount.value === 0) return

  const confirmed = await confirmWithDialog(
    t('settings_labels.tools.scrape_all_tags_confirm', { count: allTagsCount.value }),
    {confirmText: t('common.start')},
  )
  if (!confirmed) return

  await runForAll(selected_meta.value)
}

async function confirmScrapeAllScenes() {
  if (!selectedVideoMediaType.value || allVideosCount.value === 0) return

  const confirmed = await confirmWithDialog(
    t('settings_labels.tools.scrape_all_scenes_confirm', { count: allVideosCount.value }),
    {confirmText: t('common.start')},
  )
  if (!confirmed) return

  await runSceneScrapeForAll(selectedVideoMediaType.value.id)
  void identificationStats.value?.refresh()
}

async function confirmIdentifyUnidentified() {
  if (!selectedVideoMediaType.value || unidentifiedCount.value === 0) return

  const confirmed = await confirmWithDialog(
    t('settings_labels.tools.identify_unidentified_confirm', { count: unidentifiedCount.value }),
    {confirmText: t('common.start')},
  )
  if (!confirmed) return

  await runForUnidentified(selectedVideoMediaType.value.id)
  void refreshUnidentifiedCount()
  void identificationStats.value?.refresh()
}

async function updateSettings(meta: Meta) {
  const allMeta = store.meta || []
  for (const item of allMeta) {
    try {
      await typedApi.updateMeta(item.id, {scraper: false})
    } catch (error) {
      console.error("Error updating meta setting:", error)
    }
  }

  try {
    await typedApi.updateMeta(meta.id, {scraper: true})

    void reloadMetaCatalog()
  } catch (error) {
    console.error("Error updating selected meta:", error)
  }
}

function resolveVideoMediaTypeFromRoute(): MediaType | undefined {
  const raw = Number(route.query.mediaTypeId)
  if (!Number.isFinite(raw) || raw <= 0) return undefined
  return videoMediaTypes.value.find((item) => Number(item.id) === raw)
}

function syncSelectedVideoMediaType() {
  selectedVideoMediaType.value =
    resolveVideoMediaTypeFromRoute() || selectedVideoMediaType.value || videoMediaTypes.value[0]
}

onMounted(async () => {
  tpdbApiKey.value = readTpdbApiKeyForUi(
    settingsStore.tpdbApiKey,
    readGlobalConfigString(store.config, 'tpdbApiKey'),
  )
  selected_meta.value = meta_tags.value.find(i => i.scraper)
  syncSelectedVideoMediaType()
  syncSelectedMarkerMeta()
  await refreshAllVideosCount()
  await refreshUnidentifiedCount()
})

watch(selectedVideoMediaType, () => {
  void refreshAllVideosCount()
  void refreshUnidentifiedCount()
})

watch(
  () => route.query.mediaTypeId,
  () => {
    syncSelectedVideoMediaType()
  },
)

watch(
  () => store.meta,
  () => {
    if (selected_meta.value) {
      selected_meta.value = meta_tags.value.find(
        (item) => item.id === selected_meta.value?.id,
      ) || selected_meta.value
    } else {
      selected_meta.value = meta_tags.value.find(i => i.scraper)
    }

    syncSelectedMarkerMeta()
  },
  { deep: true },
)

watch(
  () => settingsStore.sceneScraperMarkerMetaId,
  () => {
    syncSelectedMarkerMeta()
  },
)
</script>

<style scoped>
.scraper-field {
  max-width: 36rem;
}

/* One readable column: every block is its own section with a heading. */
.plugin-scraper-settings__grid {
  grid-template-columns: minmax(0, 1fr);
  max-width: 56rem;
}
</style>
