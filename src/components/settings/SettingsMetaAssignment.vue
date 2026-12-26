<template>
  <div id="settings-meta-assignment" class="settings-meta-assignment">
    <div class="settings-meta-assignment__intro mb-4">
      <SettingsCategoryDivider
        :title="t('settings_labels.field_pinning.title')"
        icon="pin-outline"
      >
        <template #actions>
          <button-documentation id="meta.assign"/>
        </template>
      </SettingsCategoryDivider>

      <div class="text-caption text-medium-emphasis">
        {{ t('settings_labels.field_pinning.hint') }}
      </div>
    </div>

    <SettingsSegmentedControl
      v-model="viewMode"
      class="settings-meta-assignment__toggle mb-4"
      :label="t('settings_labels.field_pinning.title')"
      :items="[
        {value: 'media', title: t('settings_labels.field_pinning.view_by_media'), icon: 'mdi-file-outline'},
        {value: 'tags', title: t('settings_labels.field_pinning.view_by_tags'), icon: 'mdi-tag-multiple-outline'},
      ]"
    />

    <div v-if="!hasItems" class="layout-img">
      <v-img src="/images/no-data.svg" max-height="30vh" class="my-4" contain/>
      <div class="text-medium-emphasis">
        {{ viewMode === 'media'
          ? t('meta.settings.no_media_types_available')
          : t('settings_labels.field_pinning.no_tag_categories') }}
      </div>
    </div>

    <div v-else class="settings-meta-assignment__layout">
      <aside class="settings-meta-assignment__sidebar">
        <button
          v-if="xs && selectedItem"
          type="button"
          class="assignment-picker"
          :aria-expanded="navOpen"
          :aria-label="`${navTitle}: ${selectedItem.title}`"
          @click="pickerOpen = !pickerOpen"
        >
          <v-icon size="20" color="primary">mdi-{{ selectedItem.icon || 'shape' }}</v-icon>
          <span class="assignment-picker__title">{{ selectedItem.title }}</span>
          <span class="assignment-nav__count" :title="selectedItem.pinnedCountHint">{{ selectedItem.pinnedCount }}</span>
          <v-icon size="20" :icon="navOpen ? 'mdi-chevron-up' : 'mdi-chevron-down'"/>
        </button>
        <nav v-show="navOpen" class="assignment-nav" :class="{'assignment-nav--list': xs}" :aria-label="navTitle">
          <button
            v-for="item in listItems"
            :key="item.id"
            type="button"
            class="assignment-nav__item"
            :class="{'assignment-nav__item--active': selectedIds[0] === item.id}"
            :aria-current="selectedIds[0] === item.id ? 'true' : undefined"
            @click="selectItem(item.id)"
          >
            <v-icon size="18" class="assignment-nav__icon">mdi-{{ item.icon || 'shape' }}</v-icon>
            <span class="assignment-nav__title">{{ item.title }}</span>
            <span
              class="assignment-nav__count"
              :class="{'assignment-nav__count--empty': !item.pinnedCount}"
              :title="item.pinnedCountHint"
            >{{ item.pinnedCount }}</span>
          </button>
        </nav>
      </aside>

      <main class="settings-meta-assignment__panel">
        <div v-if="!selectedItem" class="settings-meta-assignment__placeholder">
          <v-icon size="56" color="grey-lighten-1" class="mb-3">mdi-eye-outline</v-icon>
          <div class="text-body-1 text-medium-emphasis">
            {{ viewMode === 'media'
              ? t('settings_labels.field_pinning.select_media_type')
              : t('settings_labels.field_pinning.select_tag_category') }}
          </div>
        </div>

        <MetaAssignmentPanel
          v-else-if="selectedMediaTypeItem"
          :key="`media_${selectedMediaTypeItem.id}`"
          mode="from-media-type"
          :media-type="selectedMediaTypeItem"
          :show-warning="false"
          :show-anchor="false"
          @meta-updated="onAssignmentUpdated"
        />

        <MetaAssignmentPanel
          v-else-if="selectedMetaItem"
          :key="`meta_${selectedMetaItem.id}`"
          mode="from-meta"
          :meta="selectedMetaItem"
          :show-warning="false"
          :show-anchor="false"
          @pinned-meta-updated="onAssignmentUpdated"
        />
      </main>
    </div>
  </div>
</template>

<script setup lang="ts">
import SettingsSegmentedControl from '@/components/ui/SettingsSegmentedControl.vue'
import {ref, computed, watch, onMounted, onBeforeUnmount} from 'vue'
import {useRoute} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {typedApi} from '@/services/typedApi'
import orderBy from 'lodash/orderBy'
import {useAppStore} from '@/stores/app'
import {onMetaCatalogChanged} from '@/composable/metaCatalog'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import MetaAssignmentPanel from '@/components/meta/assignment/MetaAssignmentPanel.vue'
import ButtonDocumentation from '@/components/ui/ButtonDocumentation.vue'
import SettingsCategoryDivider from '@/components/ui/SettingsCategoryDivider.vue'
import type {Meta} from '@/types/stores'
import type {MediaType} from '@/types/media'
import type {MetaInMediaTypeRow} from '@/types/metaAssignment'

type AssignmentViewMode = 'media' | 'tags'

interface AssignmentListItem {
  id: number
  icon?: string
  title: string
  pinnedCount: number
  pinnedCountHint: string
  raw: MediaType | Meta
}

const {t} = useI18n()
const route = useRoute()

const viewMode = ref<AssignmentViewMode>('media')
const selectedIds = ref<number[]>([])
const {xs} = useDisplay()
/** Phones: the list opens from a button with the current choice, so the fields stay right below it. */
const pickerOpen = ref(false)
const pinnedFieldsByMediaType = ref<Record<number, number>>({})
const childPinnedByMeta = ref<Record<number, number>>({})

const mediaTypes = computed(() => useAppStore().mediaTypes || [])

const tagCategories = computed(() =>
  orderBy(
    (useAppStore().meta || []).filter((m) => m.type === 'array'),
    ['hidden', 'order'],
    ['asc', 'asc']
  )
)

const listItems = computed((): AssignmentListItem[] => {
  if (viewMode.value === 'media') {
    return mediaTypes.value.map((mt: MediaType) => {
      const pinnedCount = pinnedFieldsByMediaType.value[Number(mt.id)] || 0
      return {
        id: mt.id,
        icon: mt.icon,
        title: getMediaTypeName(mt, t),
        pinnedCount,
        pinnedCountHint: t('settings_labels.field_pinning.assigned_fields_count', {count: pinnedCount}),
        raw: mt,
      }
    })
  }

  return tagCategories.value.map((meta: Meta) => {
    const childCount = childPinnedByMeta.value[Number(meta.id)] || 0
    return {
      id: meta.id,
      icon: meta.icon,
      title: meta.name ?? '',
      pinnedCount: childCount,
      pinnedCountHint: t('settings_labels.field_pinning.child_fields_count', {count: childCount}),
      raw: meta,
    }
  })
})

const hasItems = computed(() => listItems.value.length > 0)

const navTitle = computed(() =>
  viewMode.value === 'media'
    ? t('settings_labels.field_pinning.view_by_media')
    : t('settings_labels.field_pinning.view_by_tags')
)

const selectedItem = computed(() => {
  const id = selectedIds.value[0]
  if (!id) return null
  return listItems.value.find((item) => item.id === id) || null
})

const navOpen = computed(() => !xs.value || pickerOpen.value || !selectedItem.value)

function selectItem(id: number) {
  selectedIds.value = [id]
  pickerOpen.value = false
}

const selectedMediaTypeItem = computed((): MediaType | null => {
  if (viewMode.value !== 'media') return null
  const id = selectedIds.value[0]
  if (!id) return null
  return mediaTypes.value.find((item) => item.id === id) ?? null
})

const selectedMetaItem = computed((): Meta | null => {
  if (viewMode.value !== 'tags') return null
  const id = selectedIds.value[0]
  if (!id) return null
  return tagCategories.value.find((item) => item.id === id) ?? null
})

const loadAssignmentCounts = async () => {
  try {
    const [mediaTypeRows, pinnedMetaRows] = await Promise.all([
      typedApi.getAllMetaInMediaType(),
      typedApi.getAllPinnedMeta(),
    ])

    const fieldsByMedia: Record<number, number> = {}

    for (const row of mediaTypeRows.data || []) {
      const mediaTypeId = Number(row.mediaTypeId)
      fieldsByMedia[mediaTypeId] = (fieldsByMedia[mediaTypeId] || 0) + 1
    }

    const childByMeta: Record<number, number> = {}
    for (const row of pinnedMetaRows.data || []) {
      const metaId = Number(row.metaId)
      childByMeta[metaId] = (childByMeta[metaId] || 0) + 1
    }

    pinnedFieldsByMediaType.value = fieldsByMedia
    childPinnedByMeta.value = childByMeta
  } catch (e) {
    console.error('Error loading assignment counts:', e)
  }
}

const selectFromRoute = () => {
  const routeView = route.query.view
  if (routeView === 'media' || routeView === 'tags') {
    viewMode.value = routeView
  }

  const mediaTypeId = Number(route.query.mediaTypeId)
  const metaId = Number(route.query.metaId)

  if (viewMode.value === 'media' && mediaTypeId) {
    selectedIds.value = [mediaTypeId]
    return
  }

  if (viewMode.value === 'tags' && metaId) {
    selectedIds.value = [metaId]
  }
}

const ensureSelection = () => {
  if (selectedIds.value.length && listItems.value.some((i) => i.id === selectedIds.value[0])) {
    return
  }
  if (listItems.value.length) {
    selectedIds.value = [listItems.value[0].id]
  } else {
    selectedIds.value = []
  }
}

const onAssignmentUpdated = (items?: MetaInMediaTypeRow[]) => {
  const selectedId = selectedIds.value[0]
  if (viewMode.value === 'media' && selectedId != null && Array.isArray(items)) {
    pinnedFieldsByMediaType.value = {
      ...pinnedFieldsByMediaType.value,
      [selectedId]: items.length,
    }
  }
  void loadAssignmentCounts()
}

watch(viewMode, () => {
  pickerOpen.value = false
  ensureSelection()
})

watch(listItems, () => {
  ensureSelection()
})

watch(() => route.fullPath, () => {
  selectFromRoute()
  ensureSelection()
})

let unsubscribeMetaCatalog: (() => void) | null = null

onMounted(async () => {
  await loadAssignmentCounts()
  selectFromRoute()
  ensureSelection()
  unsubscribeMetaCatalog = onMetaCatalogChanged(() => {
    void loadAssignmentCounts()
  })
})

onBeforeUnmount(() => {
  unsubscribeMetaCatalog?.()
  unsubscribeMetaCatalog = null
})
</script>
