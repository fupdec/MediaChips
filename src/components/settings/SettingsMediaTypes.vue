<template>
  <div class="media-types-settings mx-4">
    <SettingsCategoryDivider
      :title="t('settings.tabs.media')"
      icon="file-outline"
    >
      <template #actions>
        <v-btn
          color="success"
          rounded="pill"
          variant="flat"
          class="ms-auto pr-4"
          prepend-icon="mdi-plus"
          :text="t('common.add')"
          @click="dialogAdd = true"
        />
      </template>
    </SettingsCategoryDivider>

    <div v-if="!mediaTypes.length" class="settings-empty text-center py-10 px-4">
      <div class="settings-empty__icon mb-3" aria-hidden="true">
        <v-icon icon="mdi-file-outline" size="28"/>
      </div>
      <div class="text-body-1 font-weight-medium mb-1">
        {{ t('media.type.empty') }}
      </div>
      <div class="text-caption text-medium-emphasis">
        {{ t('media.type.empty_hint') }}
      </div>
    </div>

    <div v-else class="media-types-settings__grid">
      <button
        v-for="m in sortedMediaTypesList"
        :key="m.id"
        type="button"
        class="media-type-card"
        :class="{'media-type-card--hidden': m.hidden}"
        :disabled="!isEditableMediaType(m)"
        @click="open(m)"
      >
        <span class="media-type-card__icon" aria-hidden="true">
          <v-icon :icon="`mdi-${m.icon || 'shape'}`" size="22"/>
        </span>
        <span class="media-type-card__body">
          <span class="media-type-card__name">{{ getMediaTypeName(m, t) }}</span>
          <span class="media-type-card__extensions">{{ parseMediaTypeExtensions(m.extensions).join(', ') }}</span>
          <span v-if="m.hidden" class="media-type-card__badge">
            <v-icon icon="mdi-eye-off-outline" size="14"/>
            {{ t('media.type.hidden_in_navbar') }}
          </span>
        </span>
        <v-icon class="media-type-card__arrow" icon="mdi-chevron-right" size="20"/>
      </button>
    </div>

    <DialogMediaTypeAdd
      v-if="dialogAdd"
      :dialog="dialogAdd"
      @added="finishAdding"
      @close="dialogAdd = false"
    />

    <DialogMediaTypeEdit
      v-if="dialogEdit"
      :dialog="dialogEdit"
      :media="selected"
      @update="updateMediaTypes"
      @close="dialogEdit = false"
    />
  </div>
</template>

<script setup lang="ts">
import {ref, computed, onMounted, defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {reloadMediaTypesCatalog} from '@/composable/appCatalogs'
import orderBy from 'lodash/orderBy'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {isEditableMediaType, parseMediaTypeExtensions} from '@/utils/mediaType'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import type {MediaType} from '@/types/media'

interface EditableMediaType extends MediaType {
  custom?: boolean
}

const DialogMediaTypeAdd = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaTypeAdd.vue')
)
const DialogMediaTypeEdit = defineAsyncComponent(() =>
  import('@/components/dialogs/DialogMediaTypeEdit.vue')
)

const appStore = useAppStore()
const {t} = useI18n()

const selected = ref<EditableMediaType | undefined>(undefined)
const dialogAdd = ref(false)
const dialogEdit = ref(false)

const mediaTypes = computed(() => appStore.mediaTypes)
const sortedMediaTypesList = computed(() => orderBy(mediaTypes.value, ['order', 'name']))

onMounted(() => {
  void reloadMediaTypesCatalog()
})

function finishAdding() {
  dialogAdd.value = false
  void reloadMediaTypesCatalog()
}

function open(media: EditableMediaType) {
  if (!isEditableMediaType(media)) return
  selected.value = media
  dialogEdit.value = true
}

function updateMediaTypes() {
  void reloadMediaTypesCatalog()
  dialogEdit.value = false
}
</script>

<style scoped>
.settings-empty {
  border-radius: 22px;
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.14);
  background:
    radial-gradient(80% 120% at 50% 0%, rgba(var(--v-theme-primary), 0.08), transparent 65%),
    rgba(var(--v-theme-on-surface), 0.02);
}

.settings-empty__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 56px;
  height: 56px;
  border-radius: 18px;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.12);
}

.media-types-settings__grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 240px), 1fr));
  gap: 10px;
}

.media-type-card {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
  padding: 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: 16px;
  background: rgba(var(--v-theme-on-surface), .025);
  color: inherit;
  text-align: start;
  cursor: pointer;
  transition: background-color .15s, border-color .15s;
}

.media-type-card:not(:disabled):hover {
  border-color: rgba(var(--v-theme-primary), .35);
  background: rgba(var(--v-theme-primary), .05);
}

.media-type-card:focus-visible {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}

.media-type-card:disabled {
  cursor: default;
  opacity: .5;
}

.media-type-card__icon {
  display: grid;
  flex-shrink: 0;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 12px;
  background: rgba(var(--v-theme-primary), .12);
  color: rgb(var(--v-theme-primary));
}

.media-type-card__body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.media-type-card__name {
  font-size: .9375rem;
  font-weight: 600;
  line-height: 1.35;
  overflow-wrap: anywhere;
}

.media-type-card__extensions {
  overflow: hidden;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
  line-height: 1.4;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.media-type-card__badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: rgba(var(--v-theme-on-surface), .65);
  font-size: .75rem;
}

.media-type-card__arrow {
  flex-shrink: 0;
  opacity: .5;
}

.media-type-card--hidden {
  border-style: dashed;
  background: transparent;
}

.media-type-card--hidden .media-type-card__icon {
  background: rgba(var(--v-theme-on-surface), .06);
  color: rgba(var(--v-theme-on-surface), .6);
}

@media (prefers-reduced-motion: reduce) {
  .media-type-card {
    transition: none;
  }
}
</style>
