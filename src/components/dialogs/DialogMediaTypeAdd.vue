<template>
  <AppDialog
    v-if="dialog"
    :model-value="dialog"
    :title="t('media.type.adding_media_type')"
    icon="shape-plus-outline"
    :buttons="buttons"
    :guard="guard"
  >
    <v-form
      v-model="valid"
      ref="form"
      @submit.prevent="addMeta"
    >
      <!-- Browsers submit a form with several fields on Enter only if it has a submit button. -->
      <button type="submit" hidden />
      <IconNameRow :icon="icon" @apply="changeIcon">
        <v-text-field
          v-model="name"
          autofocus
          :rules="[nameRules]"
          :label="t('common.name')"
          variant="outlined"
          density="comfortable"
          rounded="lg"
          hide-details="auto"
        />
      </IconNameRow>

      <MediaKindSelect v-model="kind"/>

      <v-combobox
        :model-value="extensions"
        :hide-no-data="!search"
        :items="[]"
        :rules="[v => v.length > 0 || t('validation.extension_required')]"
        v-model:search="search"
        hide-selected
        :label="t('media.type.extensions')"
        :hint="t('media.type.file_extensions_hint')"
        multiple
        chips
        closable-chips
        variant="outlined"
        density="comfortable"
        rounded="lg"
        class="mb-3"
        hide-details="auto"
        persistent-hint
        @update:model-value="setExtensions"
      >
        <template #no-data>
          <v-list-item @click="addExt">
            <span class="mr-2 text-subtitle-2">{{ t('common.add') }}</span>
            <v-chip size="small">
              {{ search }}
            </v-chip>
          </v-list-item>
        </template>
      </v-combobox>

      <div v-if="suggestions.length" class="media-type-add__suggestions">
        <div class="media-type-add__suggestions-head">
          <span>{{ t('media.type.suggested_extensions') }}</span>
          <button type="button" class="media-type-add__all" @click="setExtensions([...extensions, ...suggestions])">
            {{ t('systemBar.select_all') }}
          </button>
        </div>
        <div class="media-type-add__suggestions-list">
          <button
            v-for="ext in suggestions"
            :key="ext"
            type="button"
            class="media-type-add__suggestion"
            @click="setExtensions([...extensions, ext])"
          >
            <v-icon icon="mdi-plus" size="14"/>
            {{ ext }}
          </button>
        </div>
      </div>

      <MediaExtensionOverlap :extensions="extensions"/>

      <div class="media-type-add__label">{{ t('meta.settings.image_aspect_ratio') }}</div>
      <AspectRatioPicker v-model="imageAspectRatio" allow-auto/>
    </v-form>
  </AppDialog>
</template>

<script setup lang="ts">
import IconNameRow from './IconNameRow.vue'
import MediaExtensionOverlap from './MediaExtensionOverlap.vue'
import MediaKindSelect from './MediaKindSelect.vue'
import {useAppStore} from '@/stores/app'
import {
  MEDIA_KIND_ICONS,
  findBuiltInMediaTypeByKind,
  normalizeExtensionInput,
  parseMediaTypeExtensions,
  type MediaKind,
} from '@/utils/mediaType'
import {ref, computed} from 'vue'
import {useI18n} from 'vue-i18n'
import type {VFormInstance} from '@/types/vue'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {typedApi} from '@/services/typedApi'
import {validateName} from '@/services/formatUtils'
import AppDialog from '@/components/elements/AppDialog.vue'
import AspectRatioPicker from '@/components/ui/AspectRatioPicker.vue'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'


defineProps({
  dialog: Boolean,
})

const emit = defineEmits(['close', 'added'])

const {t} = useI18n()
const app = useAppStore()
const form = ref<VFormInstance>(null)

const valid = ref(false)
const saving = ref(false)
const kind = ref<MediaKind>()
const name = ref('')
const extensions = ref<string[]>([])
const search = ref('')
const pickedIcon = ref('')
const imageAspectRatio = ref<number | null>(null)

/** Follows the kind until the user picks an icon. */
const icon = computed(() => pickedIcon.value || (kind.value ? MEDIA_KIND_ICONS[kind.value] : 'shape'))

/** What the built-in section of this kind opens, minus what is already in the field. */
const suggestions = computed(() => {
  if (!kind.value) return []
  const builtIn = findBuiltInMediaTypeByKind(app.mediaTypes, kind.value)
  return parseMediaTypeExtensions(builtIn?.extensions).filter(ext => !extensions.value.includes(ext))
})

const buttons = computed(() => [
  {
    icon: 'plus',
    text: t('common.add'),
    color: 'success',
    shortcut: 'mod+s',
    loading: saving.value,
    function: () => {
      void addMeta()
    },
  },
])

function addExt() {
  setExtensions([...extensions.value, search.value])
  search.value = ''
}

/** `null` comes from the form reset. */
function setExtensions(values: string[] | null) {
  extensions.value = normalizeExtensionInput(values || [])
}

function changeIcon(selectedIcon: string) {
  pickedIcon.value = selectedIcon
}

function nameRules(string: string) {
  const result = validateName(string)
  return result === true ? true : t(result)
}

async function addMeta() {
  if (saving.value) return
  if (form.value) {
    const {valid: isValid} = await form.value.validate()
    if (!isValid || saving.value) return
  }

  if (!kind.value) return
  saving.value = true
  try {
    await typedApi.createMediaType({
      type: kind.value,
      name: name.value,
      extensions: [...extensions.value].sort().join(','),
      icon: icon.value,
      imageAspectRatio: imageAspectRatio.value,
    })

    emit('added')
    close()
  } catch (error) {
    console.error('Error adding media type:', error)
    void notifyRequestError(error)
  } finally {
    saving.value = false
  }
}

function close() {
  if (form.value) {
    form.value.reset()
  }
  kind.value = undefined
  name.value = ''
  extensions.value = []
  search.value = ''
  pickedIcon.value = ''
  imageAspectRatio.value = null

  emit('close')
}

const guard = useUnsavedGuard({
  snapshot: () => ({
    kind: kind.value,
    name: name.value || '',
    extensions: extensions.value || [],
    icon: icon.value,
    imageAspectRatio: imageAspectRatio.value,
  }),
  close,
  busy: () => saving.value,
})
</script>

<style scoped>
.media-type-add__label {
  margin: 16px 0 8px;
  font-size: .875rem;
  font-weight: 600;
}

.media-type-add__suggestions {
  margin-bottom: 16px;
}

.media-type-add__suggestions-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 8px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
}

.media-type-add__suggestions-list {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.media-type-add__all,
.media-type-add__suggestion {
  cursor: pointer;
}

.media-type-add__all {
  color: rgb(var(--v-theme-primary));
  font-weight: 600;
}

.media-type-add__suggestion {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 10px 4px 7px;
  border: 1px dashed rgba(var(--v-theme-on-surface), .2);
  border-radius: 999px;
  color: inherit;
  font-size: .8125rem;
  line-height: 1.4;
  transition: background-color .15s, border-color .15s;
}

.media-type-add__suggestion:hover {
  border-color: rgba(var(--v-theme-primary), .5);
  background: rgba(var(--v-theme-primary), .08);
}

.media-type-add__all:focus-visible,
.media-type-add__suggestion:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}
</style>
