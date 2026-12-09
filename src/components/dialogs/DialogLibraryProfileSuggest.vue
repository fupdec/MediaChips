<template>
  <v-dialog
    :model-value="dialogs.libraryProfileSuggest.show"
    persistent
    width="640"
    @update:model-value="onDialogToggle"
  >
    <v-card rounded="lg">
      <DialogHeader
        :header="t('library_profile_suggest.title')"
        :subheader="t('library_profile_suggest.subtitle')"
        icon="shape-outline"
        closable
        @close="dismiss"
      />

      <v-card-text class="pt-2 pb-0">
        <div
          v-if="reasonChips.length"
          class="d-flex flex-wrap ga-2 mb-4"
        >
          <v-chip
            v-for="chip in reasonChips"
            :key="chip.key"
            size="small"
            variant="tonal"
            color="primary"
            :prepend-icon="chip.icon"
          >
            {{ chip.label }}
          </v-chip>
        </div>

        <div class="d-flex flex-column ga-2">
          <button
            v-for="profile in visibleProfiles"
            :key="profile.id"
            type="button"
            class="profile-card text-left"
            :class="{'profile-card--selected': selected === profile.id}"
            @click="selected = profile.id"
          >
            <div class="d-flex align-start ga-3">
              <v-avatar
                :color="selected === profile.id ? 'primary' : undefined"
                :variant="selected === profile.id ? 'flat' : 'tonal'"
                size="40"
              >
                <v-icon>{{ profile.icon }}</v-icon>
              </v-avatar>
              <div class="flex-grow-1 min-w-0">
                <div class="d-flex align-center ga-2">
                  <div class="text-body-1 font-weight-medium">
                    {{ t(`library_profile_suggest.profiles.${profile.id}.title`) }}
                  </div>
                  <v-chip
                    v-if="payload?.suggested === profile.id"
                    size="x-small"
                    color="primary"
                    variant="tonal"
                  >
                    {{ t('library_profile_suggest.best_match') }}
                  </v-chip>
                </div>
                <div class="text-body-2 text-medium-emphasis">
                  {{ t(`library_profile_suggest.profiles.${profile.id}.body`) }}
                </div>
              </div>
            </div>
          </button>
        </div>

        <v-alert
          v-if="showAdultPluginHint"
          type="info"
          variant="tonal"
          density="compact"
          class="mt-4"
        >
          {{ t('library_profile_suggest.adult_plugin_required') }}
          <v-btn
            class="ms-2"
            size="small"
            variant="text"
            color="primary"
            @click="openPlugins"
          >
            {{ t('library_profile_suggest.open_plugins') }}
          </v-btn>
        </v-alert>
      </v-card-text>

      <v-card-actions class="px-4 pb-4 pt-4 flex-wrap ga-2">
        <v-btn
          variant="text"
          @click="browseRecipes"
        >
          {{ t('library_profile_suggest.browse_recipes') }}
        </v-btn>
        <v-spacer />
        <v-btn
          variant="text"
          :disabled="busy"
          @click="dismiss"
        >
          {{ t('library_profile_suggest.not_now') }}
        </v-btn>
        <v-btn
          color="primary"
          variant="flat"
          :loading="busy"
          :disabled="!canApply"
          @click="applySelected"
        >
          {{ t('library_profile_suggest.apply') }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRouter} from 'vue-router'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import {useDialogsStore} from '@/stores/dialogs'
import {isAdultUiAvailable} from '@/services/adultFeatures'
import {setOption} from '@/services/settingsService'
import {typedApi} from '@/services/typedApi'
import {setNotification} from '@/services/notificationService'
import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {reloadTagsCatalog} from '@/composable/appCatalogs'
import {openAdultOnboarding} from '@/composable/useAdultOnboarding'
import {openLibraryProfileChooser} from '@/services/libraryProfileSuggest'
import {
  LIBRARY_PROFILE_REMINDER_KIND,
  clearSetupReminderTask,
  upsertSetupReminderTask,
} from '@/services/setupReminderTasks'
import {useSettingsStore} from '@/stores/settings'
import type {LibraryProfileId} from '@shared/libraryProfileScore'
import type {ChipRecipe} from '@shared/chipRecipe'

const {t, te} = useI18n()
const router = useRouter()
const dialogs = useDialogsStore()
const settingsStore = useSettingsStore()

const busy = ref(false)
const selected = ref<LibraryProfileId | null>(null)

const payload = computed(() => dialogs.libraryProfileSuggest.payload)
const adultUiAvailable = computed(() => isAdultUiAvailable())

const allProfiles: Array<{id: LibraryProfileId; icon: string}> = [
  {id: 'adult', icon: 'mdi-account-heart-outline'},
  {id: 'movies', icon: 'mdi-movie-open-outline'},
  {id: 'photos', icon: 'mdi-image-multiple-outline'},
]

const visibleProfiles = computed(() => {
  if (adultUiAvailable.value) return allProfiles
  return allProfiles.filter((profile) => profile.id !== 'adult')
})

const showAdultPluginHint = computed(() => {
  if (adultUiAvailable.value) return false
  const scores = payload.value?.scores
  if (!scores) return false
  return (scores.adult ?? 0) >= Math.max(scores.movies ?? 0, scores.photos ?? 0)
})

const canApply = computed(() => {
  if (!selected.value) return false
  if (selected.value === 'adult' && !adultUiAvailable.value) return false
  return Boolean(payload.value?.recipes?.[selected.value])
})

const REASON_ICONS: Record<string, string> = {
  source_stash: 'mdi-database-import-outline',
  source_media_server: 'mdi-server-network',
  path_adult_tokens: 'mdi-folder-account-outline',
  path_movie_tokens: 'mdi-movie-open-outline',
  path_photo_tokens: 'mdi-folder-image',
  year_folder_layout: 'mdi-calendar-outline',
  image_heavy: 'mdi-image-multiple-outline',
  video_heavy: 'mdi-video-outline',
}

const reasonChips = computed(() => {
  const reasons = payload.value?.reasons || []
  return reasons.flatMap((key) => {
    const i18nKey = `library_profile_suggest.reasons.${key}`
    if (!te(i18nKey)) return []
    return [{
      key,
      label: t(i18nKey),
      icon: REASON_ICONS[key] || 'mdi-lightbulb-outline',
    }]
  })
})

watch(
  () => dialogs.libraryProfileSuggest.show,
  (show) => {
    if (!show) return
    const suggested = payload.value?.suggested
    if (suggested && visibleProfiles.value.some((profile) => profile.id === suggested)) {
      selected.value = suggested
      return
    }
    selected.value = visibleProfiles.value[0]?.id ?? null
  },
)

function onDialogToggle(value: boolean) {
  if (!value) dismiss()
}

async function persistState(value: string) {
  await setOption(value, 'libraryProfileSuggestion')
}

/** Only stamp dismissed on a first auto-offer; keep applied:* / dismissed:hidden. */
async function markDismissedIfUnset() {
  if (String(settingsStore.libraryProfileSuggestion || '') !== '') return
  await persistState('dismissed')
}

async function dismiss() {
  if (busy.value) return
  const wasUnset = String(settingsStore.libraryProfileSuggestion || '') === ''
  try {
    await markDismissedIfUnset()
  } catch (error) {
    console.error('Failed to dismiss library profile suggest:', error)
  }
  dialogs.closeLibraryProfileSuggest()

  if (!wasUnset) {
    // Manual reopen → Not now: keep / refresh the sticky reminder if still dismissed.
    if (String(settingsStore.libraryProfileSuggestion || '') === 'dismissed') {
      pinLibraryProfileReminder()
    }
    return
  }

  pinLibraryProfileReminder()
  setNotification({
    type: 'info',
    title: t('library_profile_suggest.later_toast_title'),
    text: t('library_profile_suggest.later_toast_text'),
    timeout: 12000,
    actions: [
      {
        id: 'library-profile-reopen',
        text: t('library_profile_suggest.choose_profile'),
        icon: 'shape-outline',
        action: () => {
          void openLibraryProfileChooser()
        },
        hide: true,
      },
    ],
  })
}

function pinLibraryProfileReminder() {
  upsertSetupReminderTask(LIBRARY_PROFILE_REMINDER_KIND, {
    title: t('library_profile_suggest.later_toast_title'),
    subtitle: t('library_profile_suggest.reminder_task_subtitle'),
    icon: 'shape-outline',
    clickLabel: t('library_profile_suggest.choose_profile'),
    onOpen: () => {
      void openLibraryProfileChooser()
    },
  })
}

async function browseRecipes() {
  const wasUnset = String(settingsStore.libraryProfileSuggestion || '') === ''
  try {
    await markDismissedIfUnset()
  } catch (error) {
    console.error('Failed to persist library profile suggest dismiss:', error)
  }
  if (wasUnset || String(settingsStore.libraryProfileSuggestion || '') === 'dismissed') {
    pinLibraryProfileReminder()
  }
  dialogs.closeLibraryProfileSuggest()
  await router.push({path: '/settings', query: {tab: 'library', section: 'chip_recipes'}})
}

async function openPlugins() {
  await router.push({path: '/settings', query: {tab: 'plugins'}})
}

async function applySelected() {
  const profile = selected.value
  const recipeRef = profile ? payload.value?.recipes?.[profile] : null
  if (!profile || !recipeRef || busy.value) return
  if (profile === 'adult' && !adultUiAvailable.value) return

  busy.value = true
  try {
    const file = await typedApi.getChipRecipeCatalogFile(recipeRef.path)
    const recipe = file.data as ChipRecipe
    const response = await typedApi.importChipRecipe(recipe)
    const result = response.data as {
      fieldsCreated?: number
      tagsCreated?: number
      pinsCreated?: number
    }
    await reloadMetaCatalog()
    await reloadTagsCatalog()
    await persistState(`applied:${profile}`)
    clearSetupReminderTask(LIBRARY_PROFILE_REMINDER_KIND)
    dialogs.closeLibraryProfileSuggest()

    setNotification({
      type: 'success',
      title: t('library_profile_suggest.apply_success_title'),
      text: t('library_profile_suggest.apply_success_text', {
        profile: t(`library_profile_suggest.profiles.${profile}.title`),
        fields: result.fieldsCreated ?? 0,
        tags: result.tagsCreated ?? 0,
      }),
    })

    if (profile === 'adult' && adultUiAvailable.value) {
      // Leave any adult reminder in place (or create below via coach park on Later).
      // Do not clear here — closing the coach without finishing must keep the task.
      openAdultOnboarding()
    }
  } catch (error) {
    setNotification({
      type: 'error',
      title: t('library_profile_suggest.apply_error_title'),
      text: error instanceof Error ? error.message : String(error),
    })
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.profile-card {
  border: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  border-radius: 12px;
  padding: 12px 14px;
  background: transparent;
  cursor: pointer;
  transition: border-color 0.15s ease, background-color 0.15s ease;
}

.profile-card:hover {
  border-color: rgb(var(--v-theme-primary));
}

.profile-card--selected {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.08);
}
</style>
