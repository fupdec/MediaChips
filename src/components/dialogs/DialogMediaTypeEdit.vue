<template>
  <div>
    <AppDialog
      :model-value="dialogModel"
      :title="translate('media.type.media_header', {name: getMediaTypeName(media, translate)})"
      icon="shape-outline"
      size="lg"
      :buttons="buttons"
      :guard="guard"
      content-class="dialog-position-start meta-manager-dialog"
    >
      <div
        class="meta-manager-tabs-layout"
        :class="{'meta-manager-tabs-layout--vertical': mdAndUp}"
      >
        <v-tabs
          v-model="editTab"
          :direction="mdAndUp ? 'vertical' : undefined"
          density="compact"
          class="meta-manager-tabs"
          :class="mdAndUp ? '' : 'mb-4'"
          color="primary"
          :grow="!mdAndUp"
        >
          <v-tab value="basics" prepend-icon="mdi-cog-outline">
            {{ translate('meta.dialogs.tab_basics') }}
          </v-tab>
          <v-tab value="where" prepend-icon="mdi-pin-outline">
            {{ translate('meta.dialogs.tab_where') }}
          </v-tab>
        </v-tabs>

        <div class="dialog-settings-stack">
          <template v-if="editTab === 'basics'">
            <SettingsSection padded>
              <v-form
                v-model="valid"
                ref="form"
                @submit.prevent="apply"
              >
                <button type="submit" hidden />
                <IconNameRow :icon="icon" @apply="changeIcon">
                  <v-text-field
                    v-model="name"
                    :rules="[nameRules]"
                    :label="translate('common.name')"
                    density="comfortable"
                    variant="outlined"
                    rounded="lg"
                    hide-details="auto"
                  />
                </IconNameRow>
                <MediaKindSelect
                  v-if="!isBuiltInMediaType(media)"
                  v-model="kind"
                  :disabled="kindLocked"
                />
                <v-combobox
                  v-model="extensions"
                  :hide-no-data="!search"
                  :items="[]"
                  :rules="[
                    (v) => v.length > 0 || translate('validation.extension_required'),
                  ]"
                  :label="translate('media.type.extensions')"
                  :hint="translate('media.type.file_extensions_hint')"
                  multiple
                  chips
                  closable-chips
                  clearable
                  class="mb-3"
                  density="comfortable"
                  variant="outlined"
                  rounded="lg"
                  hide-details="auto"
                  v-model:search="search"
                >
                  <template v-slot:no-data>
                    <v-list-item @click="addExt">
                      <span class="mr-2 text-subtitle-2">{{ translate('common.add') }}</span>
                      <v-chip size="small">
                        {{ search }}
                      </v-chip>
                    </v-list-item>
                  </template>
                </v-combobox>
                <MediaExtensionOverlap :id="media?.id" :extensions="extensions"/>
              </v-form>
            </SettingsSection>

            <SettingsSection v-if="media?.custom" padded>
              <settings-category-divider
                icon="aspect-ratio"
                compact
                :title="translate('meta.settings.image_aspect_ratio')"
              />
              <AspectRatioPicker v-model="imageAspectRatio" allow-auto/>
            </SettingsSection>

            <button
              v-if="isVideoMediaType(media)"
              type="button"
              class="marker-categories-setting"
              @click="showTagCategories = true"
            >
              <span class="marker-categories-setting__icon" aria-hidden="true">
                <v-icon icon="mdi-filter-cog-outline" size="24"/>
              </span>
              <span class="marker-categories-setting__body">
                <span class="marker-categories-setting__title">
                  {{ translate('player.mark_dialog.tag_categories') }}
                </span>
                <span class="marker-categories-setting__hint">
                  {{ translate('player.mark_dialog.tag_categories_hint') }}
                </span>
                <span class="marker-categories-setting__value">{{ markerCategoriesSummary }}</span>
              </span>
              <v-icon icon="mdi-chevron-right" size="20" class="text-medium-emphasis"/>
            </button>

            <SettingsSection padded>
              <v-switch
                v-model="hidden"
                :false-value="0"
                :true-value="1"
                :label="translate('media.type.hide_in_navbar')"
                hide-details
                inset
              />
            </SettingsSection>
          </template>

          <SettingsSection v-if="editTab === 'where' && previewMediaType?.id" padded>
            <settings-category-divider
              icon="pin-outline"
              compact
              :title="translate('meta.settings.assigned_fields')"
            />
            <div class="text-caption text-medium-emphasis mb-3">
              {{ translate('meta.settings.media_card_pinned_fields_layout') }}
            </div>

            <MetaAssignmentPanel
              :key="`media-type-pins_${previewMediaType.id}`"
              mode="from-media-type"
              :media-type="previewMediaType"
              :show-warning="false"
              :show-anchor="false"
            />
          </SettingsSection>
        </div>
      </div>
    </AppDialog>

    <DialogMarkerTagCategories v-model="showTagCategories"/>

    <DialogConfirm
      v-if="dialogDeleteMediaType"
      variant="delete"
      :dialog="dialogDeleteMediaType"
      :text="textDialogDelete"
      @close="dialogDeleteMediaType = false"
      @delete="deleteMediaType"
    />
  </div>
</template>

<script setup lang="ts">
import IconNameRow from './IconNameRow.vue'
import MediaExtensionOverlap from './MediaExtensionOverlap.vue'
import MediaKindSelect from './MediaKindSelect.vue'
import type {MediaKind} from '@/utils/mediaType'
import {ref, computed, watch, onMounted, nextTick} from 'vue'
import type {PropType} from 'vue'
import type {VFormInstance} from '@/types/vue'
import {getErrorResponseData} from '@/types/vue'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {useUnsavedGuard} from '@/composable/useUnsavedGuard'
import {typedApi} from '@/services/typedApi'
import {validateName} from '@/services/formatUtils'
import {setNotification} from '@/services/notificationService'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import AppDialog from '@/components/elements/AppDialog.vue'
import type {DialogHeaderButton} from '@/components/elements/dialogHeaderTypes'
import DialogConfirm from '@/components/dialogs/DialogConfirm.vue'
import AspectRatioPicker from '@/components/ui/AspectRatioPicker.vue'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import MetaAssignmentPanel from '@/components/meta/assignment/MetaAssignmentPanel.vue'
import DialogMarkerTagCategories from '@/components/dialogs/DialogMarkerTagCategories.vue'
import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {parseMarkerCategories} from '@/utils/markerTagCategories'
import {getCustomImageAspect, getMediaTypeKey, isBuiltInMediaType, isMediaKind, isVideoMediaType} from '@/utils/mediaType'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import type {MediaType} from '@/types/media'

type EditTab = 'basics' | 'where'

interface EditableMediaType extends MediaType {
  custom?: boolean
}

const props = defineProps({
  dialog: Boolean,
  media: {
    type: Object as PropType<EditableMediaType>,
    default: undefined,
  },
  initialTab: {
    type: String as PropType<EditTab>,
    default: 'basics',
  },
})

const emit = defineEmits(['update', 'close', 'update:dialog'])

const {mdAndUp} = useDisplay()
const {t: translate} = useI18n()
const form = ref<VFormInstance>(null)

const dialogModel = computed({
  get: () => props.dialog,
  set: (value) => emit('update:dialog', value)
})

const appStore = useAppStore()
const settingsStore = useSettingsStore()
const markerCategoriesSummary = computed(() => {
  const ids = parseMarkerCategories(settingsStore.marker_tag_categories)
  if (ids === null) return translate('player.mark_dialog.all_tag_categories')
  return appStore.meta.filter((meta) => meta.type === 'array' && ids.includes(meta.id))
    .map((meta) => meta.name).join(', ') || translate('common.none')
})
const showTagCategories = ref(false)
const dialogDeleteMediaType = ref(false)
const valid = ref(false)
const saving = ref(false)
const kindLocked = ref(true)
const kind = ref<MediaKind>()
const name = ref('')
const icon = ref('shape')
const extensions = ref<string[]>([])
const search = ref('')
const hidden = ref(0)
const imageAspectRatio = ref<number | null>(null)
const editTab = ref<EditTab>('basics')

const buttons = computed((): DialogHeaderButton[] => [
  ...(props.media?.custom ? [{
    icon: 'delete',
    text: translate('common.delete'),
    color: 'error',
    action: () => { dialogDeleteMediaType.value = true },
  }] : []),
  {
    icon: 'content-save',
    text: translate('common.save'),
    color: 'success',
    shortcut: 'mod+s',
    loading: saving.value,
    action: apply,
  },
])

const textDialogDelete = computed(() => {
  return `${translate('media.type.delete_confirm')}\n${translate('common.are_you_sure')}`
})

const previewMediaType = computed(() => {
  if (!props.media) return null
  return {
    ...props.media,
    name: name.value || props.media.name,
    icon: icon.value || props.media.icon,
    hidden: Boolean(hidden.value),
  }
})

const guard = useUnsavedGuard({
  snapshot: () => ({
    kind: kind.value,
    name: name.value || '',
    icon: icon.value,
    extensions: [...(extensions.value || [])].sort(),
    hidden: Number(hidden.value),
    imageAspectRatio: imageAspectRatio.value,
  }),
  close,
  busy: () => saving.value,
})

onMounted(() => {
  initMediaType()
  editTab.value = props.initialTab === 'where' ? 'where' : 'basics'
})

watch(() => props.media, () => {
  if (props.media) {
    initMediaType()
  }
})

watch(() => props.initialTab, (tab) => {
  editTab.value = tab === 'where' ? 'where' : 'basics'
})

function initMediaType() {
  const media = props.media
  if (!media) return

  const key = getMediaTypeKey(media)
  kind.value = isMediaKind(key) ? key : undefined
  kindLocked.value = true
  if (media.custom) {
    void typedApi.getMediaTypeById(media.id).then(({data}) => {
      if (props.media?.id === media.id) kindLocked.value = data.hasMedia !== false
    }).catch(error => notifyRequestError(error))
  }
  name.value = media.name || ''
  icon.value = media.icon || 'shape'
  extensions.value = media.extensions?.split(',') || []
  hidden.value = media.hidden ? 1 : 0
  imageAspectRatio.value = getCustomImageAspect(media)
  guard.markClean()
}

function nameRules(value: string) {
  const result = validateName(value)
  return result === true ? true : translate(result)
}

function changeIcon(newIcon: string) {
  icon.value = newIcon
}

async function apply() {
  if (editTab.value !== 'basics') {
    const nameOk = validateName(name.value) === true
    const extensionsOk = extensions.value.length > 0
    if (!nameOk || !extensionsOk) {
      editTab.value = 'basics'
      await nextTick()
      await form.value?.validate()
      return
    }
  } else {
    await form.value?.validate()
    if (!valid.value) return
  }

  if (!props.media || saving.value) return

  saving.value = true
  try {
    await typedApi.updateMediaType(props.media.id, {
      ...(!kindLocked.value && kind.value !== getMediaTypeKey(props.media) ? {type: kind.value} : {}),
      name: name.value,
      icon: icon.value,
      extensions: extensions.value.sort().join(','),
      hidden: hidden.value,
      ...(props.media.custom ? {imageAspectRatio: imageAspectRatio.value} : {}),
    })
    guard.markClean()
    emit('update')
  } catch (e) {
    console.error(e)
    void notifyRequestError(e)
  } finally {
    saving.value = false
  }
}

function addExt() {
  if (search.value && !extensions.value.includes(search.value)) {
    extensions.value.push(search.value)
  }
  search.value = ''
}

async function deleteMediaType() {
  dialogDeleteMediaType.value = false
  if (!props.media) return

  try {
    await typedApi.deleteMediaType(props.media.id)
  } catch (error) {
    console.error('Error deleting media type:', error)
    const data = getErrorResponseData<{code?: string; mediaCount?: number}>(error)
    if (data?.code === 'media_type_in_use') {
      setNotification({
        type: 'warning',
        title: translate('media.type.delete_in_use_title'),
        text: translate('media.type.delete_in_use', {count: Number(data.mediaCount) || 0}),
      })
    } else {
      void notifyRequestError(error)
    }
    return
  }

  void reloadTabsCatalog()
  emit('update')
  close()
}

function close() {
  emit('close')
  dialogModel.value = false
}
</script>

<style scoped>
.marker-categories-setting {
  display: flex;
  align-items: center;
  gap: 14px;
  width: 100%;
  padding: 16px;
  border: 1px solid rgba(var(--v-theme-primary), 0.16);
  border-radius: 16px;
  background: rgba(var(--v-theme-primary), 0.04);
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
  transition: background-color 0.15s, border-color 0.15s;
}

.marker-categories-setting:hover {
  background: rgba(var(--v-theme-primary), 0.08);
  border-color: rgba(var(--v-theme-primary), 0.35);
}

.marker-categories-setting:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 3px;
}

.marker-categories-setting__icon {
  display: grid;
  place-items: center;
  flex: 0 0 44px;
  height: 44px;
  border-radius: 12px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.1);
}

.marker-categories-setting__body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.marker-categories-setting__title {
  font-size: 0.9375rem;
  font-weight: 600;
  line-height: 1.4;
}

.marker-categories-setting__hint {
  font-size: 0.8125rem;
  line-height: 1.5;
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.marker-categories-setting__value {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: rgb(var(--v-theme-primary));
  font-size: 0.75rem;
  font-weight: 500;
}
</style>
