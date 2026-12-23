<template>
  <v-dialog
    v-model="dialogLocal"
    :fullscreen="smAndDown"
    scrollable
    width="880"
    :z-index="overlayZIndex"
    :transition="false"
    :persistent="persistent"
    :retain-focus="true"
  >
    <v-card rounded="xl">
      <DialogHeader
        icon="folder-open-outline"
        @close="dialogLocal = false"
        :header="header || t('settings_labels.database.select_folder')"
        closable
        :buttons="[
          {
            icon: 'check',
            text: confirmText || t('common.select'),
            color: 'success',
            disabled: !canConfirm,
            function: confirm,
          },
        ]"
      />

      <v-card-text class="pa-2 pa-sm-4">
        <v-alert
          v-if="pathInput && folderPath.trim() && isFolderExists === false"
          type="error"
          density="compact"
          variant="outlined"
          class="mb-3"
        >
          {{ t('settings_labels.database.folder_missing') }}
        </v-alert>

        <div
          v-if="pathInput && showNativePicker && isElectron"
          class="d-flex flex-wrap ga-2 mb-3"
        >
          <v-btn
            color="primary"
            rounded="lg"
            variant="flat"
            @click="chooseDirNative"
          >
            <v-icon start>mdi-folder-open</v-icon>
            {{ t('settings_labels.database.select_folder') }}
          </v-btn>
        </div>

        <MediaFolderBrowser
          v-if="browsePath || places.length || (pathInput && folderPath.trim())"
          :base-url="appStore.localhost || ''"
          :path="browsePath"
          :directory-loader="directoryLoader"
          :path-titles="pathTitles"
          :hide-favorites="libraryChooser || !!directoryLoader"
          :enable-folder-tags="!libraryChooser"
          :allow-file-operations="libraryChooser ? false : undefined"
          :chooser-mode="libraryChooser"
          :selected-paths="pathInput ? [] : selectedPaths"
          :places="places"
          :active-place-id="activePlaceId"
          :folders-only="!fileExtensions.length"
          :file-extensions="fileExtensions"
          :show-selection="!pathInput && (multiple || fileExtensions.length > 0)"
          @update:path="onBrowsePath"
          @update:selected-paths="onSelectedPaths"
          @select-place="onBrowsePath"
        />

        <v-alert
          v-else-if="placesLoaded && !places.length"
          type="info"
          variant="tonal"
          density="compact"
          rounded="xl"
          class="text-caption mb-3"
        >
          {{ t('media.adding.mounted_roots_empty') }}
        </v-alert>

        <v-form
          v-if="pathInput"
          ref="form"
          v-model="valid"
          class="mt-3"
        >
          <v-text-field
            v-model="folderPathModel"
            :label="t('settings_labels.database.path_to_folder')"
            :rules="[(v) => !!v || t('validation.write_path')]"
            variant="outlined"
            rounded="lg"
            density="comfortable"
            hide-details="auto"
            @blur="validateFolderPath"
          />
        </v-form>

        <div
          v-else-if="multiple && selectedPaths.length"
          class="text-caption text-medium-emphasis mt-3"
        >
          {{ t('media.adding.browser_selected_count', {count: selectedPaths.length}) }}
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import type {VFormInstance} from '@/types/vue'
import {useDisplay} from 'vuetify'
import {useI18n} from 'vue-i18n'
import {storeToRefs} from 'pinia'
import {useAppStore} from '@/stores/app'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import MediaFolderBrowser from '@/components/dialogs/MediaFolderBrowser.vue'
import {checkFileExists} from '@/services/fileService'
import {normalizePastedFilePath} from '@/utils/filePathInput'
import {typedApi} from '@/services/typedApi'
import type {BrowseDirectoryLoader, BrowsePlace} from '@/services/typedApi/browse'

const props = withDefaults(defineProps<{
  modelValue: boolean
  multiple?: boolean
  header?: string
  confirmText?: string
  initialPath?: string
  directoryLoader?: BrowseDirectoryLoader
  pathTitles?: Record<string, string>
  /** When set, picker shows matching files (e.g. zip backups) instead of folders-only. */
  fileExtensions?: string[]
  /** Show editable path field + optional existence check (move-files mode). */
  pathInput?: boolean
  /** Validate that the path exists before confirming (requires pathInput). */
  validateExists?: boolean
  /** Show native Electron directory picker button (requires pathInput). */
  showNativePicker?: boolean
  /** Raise above parent dialogs when nested. */
  zIndex?: number | string
  /** Keep open on outside click (needed when nested under another dialog). */
  persistent?: boolean
  /**
   * Choose-library-folder UX: quick places above the explorer,
   * no right-side action buttons except visibility.
   */
  libraryChooser?: boolean
}>(), {
  multiple: false,
  header: '',
  confirmText: '',
  initialPath: '',
  fileExtensions: () => [],
  pathInput: false,
  validateExists: false,
  showNativePicker: false,
  zIndex: 2500,
  persistent: false,
  libraryChooser: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: [paths: string[]]
  select: [path: string]
}>()

const {smAndDown} = useDisplay()
const {t} = useI18n()
const appStore = useAppStore()
const {isElectron} = storeToRefs(appStore)

const overlayZIndex = computed(() => {
  const raw = Number(props.zIndex)
  return Number.isFinite(raw) && raw > 0 ? raw : 2700
})

const places = ref<BrowsePlace[]>([])
const placesLoaded = ref(false)
const browsePath = ref('')
const selectedPaths = ref<string[]>([])
const folderPath = ref('')
const valid = ref(true)
const isFolderExists = ref<boolean | null>(null)
const form = ref<VFormInstance>(null)

const folderPathModel = computed({
  get: () => folderPath.value,
  set: (value: string) => {
    folderPath.value = String(normalizePastedFilePath(value) ?? '')
    isFolderExists.value = null
  },
})

const dialogLocal = computed({
  get: () => props.modelValue,
  set: (value: boolean) => emit('update:modelValue', value),
})

const activePlaceId = computed(() => {
  const current = browsePath.value
  if (!current) return null
  const matches = places.value
    .filter((place) => {
      if (current === place.path) return true
      const prefix = place.path.endsWith('/') || place.path.endsWith('\\')
        ? place.path
        : `${place.path}/`
      const prefixWin = place.path.endsWith('\\') ? place.path : `${place.path}\\`
      return current.startsWith(prefix) || current.startsWith(prefixWin)
    })
    .sort((a, b) => b.path.length - a.path.length)
  return matches[0]?.id ?? null
})

const canConfirm = computed(() => {
  if (props.pathInput) {
    return Boolean(folderPath.value.trim())
  }
  if (props.fileExtensions.length) {
    return selectedPaths.value.length > 0
  }
  if (props.multiple) return selectedPaths.value.length > 0
  return Boolean(browsePath.value.trim())
})

function defaultBrowsePath(list: BrowsePlace[]): string {
  return list.find((place) => place.id === 'home')?.path
    || list.find((place) => place.id === 'videos')?.path
    || list[0]?.path
    || ''
}

function onSelectedPaths(paths: string[]) {
  if (!props.multiple && props.fileExtensions.length && paths.length > 1) {
    const added = paths.find(path => !selectedPaths.value.includes(path))
    selectedPaths.value = [added || paths[0]]
  } else {
    selectedPaths.value = paths
  }
}

function onBrowsePath(path: string) {
  browsePath.value = path
  if (props.pathInput) {
    folderPath.value = path
    isFolderExists.value = true
  }
}

async function chooseDirNative() {
  try {
    const result = await window.electronAPI?.invoke?.('showOpenDialog', {
      properties: ['openDirectory'],
      defaultPath: folderPath.value.trim() || browsePath.value || props.initialPath,
    }) as {
      filePaths?: string[]
    } | undefined
    if (result?.filePaths?.length) {
      const next = result.filePaths[0]
      folderPath.value = next
      browsePath.value = next
      isFolderExists.value = true
    }
  } catch (error) {
    console.error('Error choosing directory:', error)
  }
}

async function loadPlaces() {
  if (props.directoryLoader) return
  try {
    const {data} = await typedApi.listBrowsePlaces()
    places.value = data.places
    const preferred = (props.pathInput ? folderPath.value.trim() : '')
      || props.initialPath?.trim()
      || defaultBrowsePath(places.value)
    browsePath.value = preferred
    if (props.pathInput && preferred && !folderPath.value.trim()) {
      folderPath.value = preferred
    }
  } catch {
    places.value = []
    browsePath.value = props.initialPath?.trim() || ''
  } finally {
    placesLoaded.value = true
  }
}

async function validateFolderPath() {
  const path = folderPath.value.trim()
  if (!path) {
    isFolderExists.value = null
    return
  }
  try {
    isFolderExists.value = await checkFileExists(path)
  } catch (error) {
    console.error('Error checking folder:', error)
    isFolderExists.value = false
  }
}

async function confirm() {
  if (!canConfirm.value) return

  if (props.pathInput) {
    if (form.value) {
      const {valid: isValid} = await form.value.validate()
      if (!isValid) return
    }
    const path = folderPath.value.trim()
    if (props.validateExists) {
      try {
        isFolderExists.value = await checkFileExists(path)
        if (!isFolderExists.value) return
      } catch (error) {
        console.error('Error checking folder:', error)
        isFolderExists.value = false
        return
      }
    }
    emit('confirm', [path])
    emit('select', path)
    dialogLocal.value = false
    return
  }

  const paths = (props.multiple || props.fileExtensions.length)
    ? [...selectedPaths.value]
    : [browsePath.value]
  const normalized = paths.map((p) => String(p || '').trim()).filter(Boolean)
  if (!normalized.length) return
  emit('confirm', normalized)
  dialogLocal.value = false
}

watch(dialogLocal, (open) => {
  if (!open) return
  selectedPaths.value = []
  placesLoaded.value = false
  isFolderExists.value = null
  if (props.pathInput) {
    folderPath.value = props.initialPath?.trim() || ''
  } else {
    // Mount the embedded browser immediately using the current destination;
    // loading the places list must not leave the dialog visually empty.
    browsePath.value = props.initialPath?.trim() || ''
  }
  void loadPlaces()
})

// The component is conditionally mounted with v-if, so initialize when already open too.
if (dialogLocal.value) {
  selectedPaths.value = []
  placesLoaded.value = false
  isFolderExists.value = null
  if (props.pathInput) {
    folderPath.value = props.initialPath?.trim() || ''
  } else {
    browsePath.value = props.initialPath?.trim() || ''
  }
  void loadPlaces()
}
</script>
