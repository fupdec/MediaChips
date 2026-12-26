<template>
  <div
    class="edit-pinned-overview"
    :class="{'edit-pinned-overview--collapsed': !expanded}"
  >
    <div class="edit-pinned-overview__surface">
      <button
        type="button"
        class="edit-pinned-overview__toggle"
        :aria-expanded="expanded"
        :aria-label="cardLabel"
        @click="toggleExpanded"
      >
        <EditPanelTitle
          :expanded="expanded"
          :icon="isMedia ? 'mdi-card-text-outline' : 'mdi-tag-outline'"
          :label="isMedia ? t('editing.card_information') : t('editing.tag_information')"
          :badges="expanded ? [] : cardSummary"
        />
        <div
          v-if="!expanded"
          class="edit-pinned-overview__toggle-progress"
        >
          <v-progress-linear
            :model-value="completionStatus"
            color="primary"
            height="3"
            rounded
          />
          <span class="edit-pinned-overview__progress-value">{{ completionStatus }}%</span>
        </div>
      </button>

      <v-expand-transition>
        <div v-show="expanded" class="edit-pinned-overview__body">
          <section v-if="cardStats.length" class="edit-pinned-overview__section">
            <div class="edit-pinned-overview__stats">
              <span
                v-for="i in cardStats"
                :key="i.name"
                class="edit-pinned-overview__stat"
              >
                <v-icon size="14">mdi-{{ i.icon }}</v-icon>
                <span class="edit-pinned-overview__stat-label">{{ i.text }}:</span>
                <span class="edit-pinned-overview__stat-value">{{ i.value || item[i.name] }}</span>
              </span>
            </div>
          </section>

          <section class="edit-pinned-overview__section">
            <div class="edit-pinned-overview__label">{{ t('editing.date_information') }}</div>
            <div class="edit-pinned-overview__stats">
              <span
                class="edit-pinned-overview__stat"
                :title="getDateByKey('createdAt')"
              >
                <v-icon size="14">mdi-calendar-plus</v-icon>
                <span class="edit-pinned-overview__stat-label">{{ t('editing.added') }}:</span>
                <span class="edit-pinned-overview__stat-value">{{ getDateAgoByKey('createdAt') }}</span>
              </span>
              <span
                class="edit-pinned-overview__stat"
                :title="getDateByKey('updatedAt')"
              >
                <v-icon size="14">mdi-calendar-edit</v-icon>
                <span class="edit-pinned-overview__stat-label">{{ t('editing.last_edit') }}:</span>
                <span class="edit-pinned-overview__stat-value">{{ getDateAgoByKey('updatedAt') }}</span>
              </span>
              <span
                class="edit-pinned-overview__stat"
                :title="getDateByKey('viewedAt')"
              >
                <v-icon size="14">mdi-eye</v-icon>
                <span class="edit-pinned-overview__stat-label">{{ t('editing.last_view') }}:</span>
                <span class="edit-pinned-overview__stat-value">{{ getDateAgoByKey('viewedAt') }}</span>
              </span>
            </div>
          </section>

          <section class="edit-pinned-overview__section edit-pinned-overview__section--progress">
            <div class="edit-pinned-overview__label">{{ t('editing.progress_filling_data') }}</div>
            <div class="edit-pinned-overview__progress">
              <v-progress-linear
                :model-value="completionStatus"
                color="primary"
                height="4"
                rounded
              />
              <span class="edit-pinned-overview__progress-value">{{ completionStatus }}%</span>
            </div>
          </section>
        </div>
      </v-expand-transition>
    </div>
    <div v-if="isMedia" ref="filesEl" class="edit-pinned-overview__surface edit-pinned-overview__files mt-2">
      <button
        type="button"
        class="edit-pinned-overview__toggle"
        :aria-expanded="panels.files"
        :aria-label="fileLabel"
        @click="panels.files = !panels.files"
      >
        <EditPanelTitle
          :expanded="panels.files"
          icon="mdi-file-outline"
          :label="t('editing.media_file_information')"
          :badges="fileBadges"
        />
      </button>
      <v-expand-transition>
        <div v-show="panels.files" class="edit-pinned-overview__body">
          <section v-if="fileStats.length" class="edit-pinned-overview__section">
            <div class="edit-pinned-overview__stats">
              <span
                v-for="i in fileStats"
                :key="i.name"
                class="edit-pinned-overview__stat"
              >
                <v-icon size="14">mdi-{{ i.icon }}</v-icon>
                <span class="edit-pinned-overview__stat-label">{{ i.text }}:</span>
                <span class="edit-pinned-overview__stat-value">{{ i.value || item[i.name] }}</span>
              </span>
            </div>
          </section>
          <slot name="files" />
        </div>
      </v-expand-transition>
    </div>
  </div>
</template>

<script setup lang="ts">
import EditPanelTitle from './EditPanelTitle.vue'
import {computed, provide, ref} from 'vue'
import {additionalFileCountKey} from './mediaFileGroups'
import {useI18n} from 'vue-i18n'
import {appIntlLocale} from '@/services/formatUtils'
import {useSettingsStore} from '@/stores/settings'
import {useEditDialogPanelsStore} from '@/stores/editDialogPanels'
import dayjs from 'dayjs'
import relativeTime from 'dayjs/plugin/relativeTime'
import 'dayjs/locale/en'
import 'dayjs/locale/de'
import 'dayjs/locale/fr'
import 'dayjs/locale/ja'
import 'dayjs/locale/ko'
import 'dayjs/locale/pl'
import 'dayjs/locale/tr'
import 'dayjs/locale/it'
import 'dayjs/locale/zh-tw'
import 'dayjs/locale/pt-br'
import 'dayjs/locale/es'
import 'dayjs/locale/zh-cn'
import 'dayjs/locale/ru'
import type {PresetMetaParam} from '@/types/itemsPage'
import type {MediaItem, Tag} from '@/types/stores'

const props = withDefaults(defineProps<{
  item: MediaItem | Tag
  isMedia?: boolean
  completionStatus?: number
  presetMeta?: PresetMetaParam[]
}>(), {
  isMedia: false,
  completionStatus: 0,
  presetMeta: () => [],
})

const settingsStore = useSettingsStore()
const panels = useEditDialogPanelsStore()
const {t} = useI18n()

const expanded = computed(() => panels.overview)
const filesEl = ref<HTMLElement | null>(null)

/** Opens the file block and brings it into view. */
function showFiles() {
  panels.files = true
  filesEl.value?.scrollIntoView({behavior: 'smooth', block: 'start'})
}

defineExpose({showFiles})

const toggleExpanded = () => {
  panels.overview = !panels.overview
}

const cardStats = computed(() => props.isMedia ? props.presetMeta.filter(meta => meta.name === 'views') : props.presetMeta)
const fileStats = computed(() => props.presetMeta.filter(meta => meta.name !== 'views'))

function summarize(stats: PresetMetaParam[]) {
  return stats.flatMap(meta => {
    const value = meta.value ?? props.item[meta.name]
    if (value == null || value === '') return []
    return [{label: `${meta.text}: ${value}`, value: String(value), icon: `mdi-${meta.icon}`}]
  }).slice(0, 3)
}

const cardSummary = computed(() => summarize(cardStats.value))
const additionalFileCount = ref(0)
provide(additionalFileCountKey, additionalFileCount)
const fileBadges = computed(() => {
  const badges = panels.files ? [] : summarize(fileStats.value)
  if (additionalFileCount.value > 0) {
    const value = String(additionalFileCount.value)
    badges.unshift({label: `${t('copies.title')}: ${value}`, value, icon: 'mdi-file-multiple-outline'})
  }
  return badges
})
const cardLabel = computed(() => {
  const title = props.isMedia ? t('editing.card_information') : t('editing.tag_information')
  return expanded.value ? title : [title, ...cardSummary.value.map(stat => stat.label)].join(', ')
})
const fileLabel = computed(() => {
  const title = t('editing.media_file_information')
  return [title, ...fileBadges.value.map(stat => stat.label)].join(', ')
})

const locale = computed(() => settingsStore.locale == 'cn' ? 'zh-cn' : settingsStore.locale == 'tw' ? 'zh-tw' : settingsStore.locale == 'pt' ? 'pt-br' : settingsStore.locale)
dayjs.extend(relativeTime)
dayjs.locale(locale.value)

const getDateByKey = (key: string) => {
  const date = props.item?.[key]
  if (date) {
    const dateObj = new Date(date as string | number | Date)
    const intl = appIntlLocale(settingsStore.locale)
    return dateObj.toLocaleDateString(intl) + ' ' + dateObj.toLocaleTimeString(intl)
  }
  return t('common.none')
}

const getDateAgoByKey = (key: string) => {
  const date = props.item?.[key]
  if (date) {
    return dayjs(date as string | number | Date).fromNow()
  }
  return t('common.never')
}
</script>
