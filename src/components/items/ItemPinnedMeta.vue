<template>
  <div
    class="nested-tags"
    :data-feature-hint="featureHintAttr"
  >

    <!-- TAG PAGE -->
    <div v-if="tagPage" class="tag-page-params">
      <!-- Hero: the headline numbers in one strip -->
      <div class="tag-page-hero">
        <div class="tag-page-stat">
          <div class="tag-page-stat__value">{{ itemRating ?? 0 }}<small>/5</small></div>
          <div class="tag-page-stat__label">
            <v-icon size="14">mdi-star-outline</v-icon>
            <span>{{ $t('meta.default_names.rating') }}</span>
          </div>
        </div>

        <div class="tag-page-stat">
          <div class="tag-page-stat__value">
            <v-icon size="26" :color="item.favorite ? 'red' : undefined">
              mdi-heart{{ item.favorite ? '' : '-outline' }}
            </v-icon>
          </div>
          <div class="tag-page-stat__label">
            <span>{{ $t('meta.default_names.favorite') }}</span>
          </div>
        </div>

        <div v-if="personAge != null" class="tag-page-stat">
          <div class="tag-page-stat__value">{{ personAge }}</div>
          <div class="tag-page-stat__label">
            <v-icon size="14">mdi-cake-variant-outline</v-icon>
            <span>{{ $t('tags.age_label') }}</span>
          </div>
        </div>

        <div v-if="tagCountries.length" class="tag-page-stat">
          <div class="tag-page-stat__value tag-page-stat__value--text">
            <span v-for="c in tagCountries" :key="c" class="tag-page-stat__country" :title="c" :aria-label="c">
              <span class="tag-country-flag">
                <country-flag :country="getCountryCode(c)" size="normal" />
              </span>
            </span>
          </div>
          <div class="tag-page-stat__label">
            <v-icon size="14">mdi-earth</v-icon>
            <span>{{ $t('meta.default_names.country') }}</span>
          </div>
        </div>

        <div v-for="meta in tagPagePresetMeta" :key="meta.name" class="tag-page-stat">
          <div class="tag-page-stat__value">{{ meta.value || item[meta.name] || 0 }}</div>
          <div class="tag-page-stat__label">
            <v-icon size="14">mdi-{{ meta.icon }}</v-icon>
            <span>{{ meta.text }}</span>
          </div>
        </div>
      </div>

      <!-- Fields grouped by kind; headings only when there is more than one group -->
      <section v-for="group in tagPageGroups" :key="group.key" class="tag-page-group">
        <button
          v-if="tagPageGroups.length > 1"
          type="button"
          class="tag-page-group__head"
          :aria-expanded="!collapsedGroups.includes(group.key)"
          @click="toggleGroup(group.key)"
        >
          <span class="tag-page-group__title">{{ $t(`tags.fields_group_${group.key}`) }}</span>
          <span class="tag-page-group__count">{{ group.categories.length }}</span>
          <v-icon size="18">{{ collapsedGroups.includes(group.key) ? 'mdi-chevron-down' : 'mdi-chevron-up' }}</v-icon>
        </button>

        <div v-show="!collapsedGroups.includes(group.key)" class="tag-page-params__fields">
          <div
            v-for="category in group.categories"
            :key="`${category.kind}_${category.metaId}_${item.id}`"
            class="tag-page-param"
            :class="{ 'tag-page-param--wide': category.items.length > 2 }"
          >
            <div v-if="category.kind === 'tags'" class="tag-page-param__value">
              <v-chip-group column>
                <span
                  v-for="tag in category.items"
                  :key="`${tag.id}_${item.id}`"
                  class="nested-tag-chip-wrap"
                  :class="{
                    'nested-tag-chip-wrap--draggable': canDragTag(tag),
                  }"
                  :draggable="canDragTag(tag)"
                  @dragstart.stop="onTagDragStart($event, tag)"
                  @dragend="onTagDragEnd"
                >
                  <v-chip
                    v-bind="tagPageChipBind"
                    :title="tag.name"
                    @click.stop.prevent="openTagPage(tag)"
                    @contextmenu.stop.prevent="showMenu($event, tag)"
                    @mouseenter="onTagHover($event, tag)"
                    @mouseleave="hideHoverImage"
                  >
                    {{ tag.name }}
                  </v-chip>
                </span>
              </v-chip-group>
            </div>

            <div v-else class="tag-page-param__value">
              <v-chip
                v-for="i in category.items"
                :key="`${i.name}_${item.id}`"
                v-bind="tagPageChipBind"
                class="tag-page-chip--copy"
                :title="formatTagPageValue(i)"
                @click.stop="copyFieldValue(i)"
              >{{ formatTagPageValue(i) }}
              </v-chip>
            </div>

            <div class="tag-page-param__title">
              <span>{{ category.kind === 'tags' ? category.items[0].meta.name : category.items[0].name }}</span>
              <v-icon size="18">mdi-{{ category.kind === 'tags' ? category.items[0].meta.icon : category.items[0].icon }}</v-icon>
            </div>
          </div>
        </div>
      </section>
    </div>

    <!-- GROUPED -->
    <div v-else-if="isGrouped">
      <!-- PRESET META GROUPED -->
      <div
        v-for="meta in visiblePresetMeta"
        :key="meta.name"
        class="category"
      >
        <div class="category-name d-flex align-center ga-1">
          <v-icon>mdi-{{ meta.icon }}</v-icon>
          {{ meta.text }}
        </div>

        <v-chip
          class="nested-value-chip"
          :label="settingsStore.show_default_meta_label == '1'"
          :variant="defaultMetaChipVariant"
          :text="String(meta.value ?? item[meta.name] ?? '')"
        ></v-chip>
      </div>

      <!-- PINNED FIELDS GROUPED -->
      <div
        v-for="category in visibleCategories"
        :key="`${category.kind}_${category.metaId}_${item.id}`"
        class="category"
      >
        <div
          class="category-name d-flex align-center ga-1"
          :title="category.kind === 'tags' ? category.items[0].meta.name : category.items[0].name"
        >
          <v-icon>mdi-{{ category.kind === 'tags' ? category.items[0].meta.icon : category.items[0].icon }}</v-icon>
          {{ category.kind === 'tags' ? category.items[0].meta.name : category.items[0].name }}
        </div>

        <template v-if="category.kind === 'tags'">
          <span
            v-for="tag in category.items"
            :key="`${tag.id}_${item.id}`"
            class="nested-tag-chip-wrap"
            :class="{
              'nested-tag-chip-wrap--label': getMetaChipLabel(tag.meta),
              'nested-tag-chip-wrap--draggable': canDragTag(tag),
            }"
            :draggable="canDragTag(tag)"
            @dragstart.stop="onTagDragStart($event, tag)"
            @dragend="onTagDragEnd"
          >
            <v-chip
              v-bind="getTagChipBind(tag)"
              :text="tag.name"
              @click.stop.prevent="openTagPage(tag)"
              @contextmenu.stop.prevent="showMenu($event, tag)"
              @mouseenter="onTagHover($event, tag)"
              @mouseleave="hideHoverImage"
            ></v-chip>
          </span>
        </template>

        <template v-else>
          <v-chip
            v-for="i in category.items"
            :key="`${i.name}_${item.id}`"
            class="nested-value-chip"
            v-bind="getValueChipBind(i)"
            :title="formatMetaValue(i)"
            :text="formatMetaValue(i)"
          ></v-chip>
        </template>
      </div>

      <div
        v-if="needsCollapse"
        class="category"
      >
        <v-chip
          class="nested-tags__toggle"
          :aria-expanded="chipsExpanded"
          variant="tonal"
          color="primary"
          :prepend-icon="chipsExpanded ? 'mdi-chevron-up' : 'mdi-dots-horizontal'"
          :text="collapseToggleLabel"
          @click.stop.prevent="toggleChipsExpanded"
        />
      </div>
    </div>

    <!-- FLAT -->
    <div v-else>
      <!-- PRESET META FLAT -->
      <v-chip
        v-for="meta in visiblePresetMeta"
        :key="meta.name"
        :title="meta.text"
        class="nested-value-chip"
        :label="settingsStore.show_default_meta_label == '1'"
        :variant="defaultMetaChipVariant"
        :prepend-icon="`mdi-${meta.icon}`"
        :text="String(meta.value ?? item[meta.name] ?? '')"
      ></v-chip>

      <!-- PINNED FIELDS FLAT -->
      <template v-for="entry in visibleFlatEntries" :key="`${entry.kind}_${entry.metaId}_${entry.data.id || entry.data.name}_${item.id}`">
        <span
          v-if="entry.kind === 'tag'"
          class="nested-tag-chip-wrap"
          :class="{
            'nested-tag-chip-wrap--label': getMetaChipLabel(entry.data.meta),
            'nested-tag-chip-wrap--draggable': canDragTag(entry.data),
          }"
          :draggable="canDragTag(entry.data)"
          @dragstart.stop="onTagDragStart($event, entry.data)"
          @dragend="onTagDragEnd"
        >
          <v-chip
            v-bind="getTagChipBind(entry.data)"
            :prepend-icon="getTagChipPrependIcon(entry.data)"
            :text="entry.data.name"
            @click.stop.prevent="openTagPage(entry.data)"
            @contextmenu.stop.prevent="showMenu($event, entry.data)"
            @mouseenter="onTagHover($event, entry.data)"
            @mouseleave="hideHoverImage"
          ></v-chip>
        </span>

        <v-chip
          v-else
          class="nested-value-chip"
          v-bind="getValueChipBind(entry.data)"
          :prepend-icon="`mdi-${entry.data.icon}`"
          :title="formatMetaValue(entry.data)"
          :text="formatMetaValue(entry.data)"
        ></v-chip>
      </template>

      <v-chip
        v-if="needsCollapse"
        class="nested-tags__toggle"
        :aria-expanded="chipsExpanded"
        variant="tonal"
        color="primary"
        :prepend-icon="chipsExpanded ? 'mdi-chevron-up' : 'mdi-dots-horizontal'"
        :text="collapseToggleLabel"
        @click.stop.prevent="toggleChipsExpanded"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, ref, watch} from 'vue'
import {limitCardMetaEntries} from '@/utils/limitCardMetaEntries'
import groupBy from 'lodash/groupBy'
import {typedApi} from '@/services/typedApi'

import {useAppStore} from '@/stores/app'
import {useSettingsStore} from '@/stores/settings'
import {useContextMenu} from '@/stores/contextMenu'
import {useDialogsStore} from '@/stores/dialogs'
import {useItemsStore} from '@/stores/items'
import {useNotificationsStore} from '@/stores/notifications'
import {useScraperStore} from '@mediachips/plugin-adult/stores/scraper'
import {notifyPerformerAutoScrapeFailure} from '@mediachips/plugin-adult/services/performerScraperNotify'
import {autoScrapeStudioTag} from '@mediachips/plugin-adult/services/studioAutoScrape'
import {notifyStudioAutoScrapeFailure} from '@mediachips/plugin-adult/services/studioScraperNotify'
import {isStudioCategory} from '@mediachips/plugin-adult/utils/studioCategory'
import {autoScrapeTmdbPersonTag} from '@mediachips/plugin-tmdb/services/tmdbPersonAutoScrape'
import {isAdultUiAvailable} from '@/services/adultFeatures'
import {isTmdbUiAvailable, isTmdbPersonCategory} from '@/services/tmdbFeatures'
import {refreshTagThumbDisplay} from '@/utils/tagThumbRefresh'

import CountryFlag from '@/components/ui/CountryFlagLazy.vue'
import {parseCountries, getCountryCode} from '@/utils/country'
import {useItemsListSync} from '@/composable/itemsListSync'
import {reloadTagsCatalog, reloadTabsCatalog} from '@/composable/appCatalogs'
import {applyTagColorFromMainImage, canPickTagColorFromImage} from '@/composable/tagColorFromMainImage'
import {refreshPageTag} from '@/composable/pageTagLayoutRemount'
import {useItemsFiltersController} from '@/composable/itemsFiltersController'
import {useSessionFocusActions} from '@/composable/useSessionFocusActions'
import {useSessionFocusStore} from '@/stores/sessionFocus'
import translate, {toLocale} from '@/utils/translate'
import {notifyRequestError} from '@/services/requestErrorNotice'
import {toChipVariant, type ChipVariant} from '@/utils/chipVariant'
import {resolveTagChipColor} from '@shared/tagChipColor'
import {useRouter} from "vue-router"
import {usePresetMeta} from "@/composable/ItemPresetMeta"
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {getFilterObject, getTagChipTextColor} from '@/services/formatUtils'
import {isNearWhiteColor} from '@/utils/headerColorUtils'
import {hideHoverImage, showHoverImage} from '@/services/hoverService'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {anchorRectFromEvent} from '@/components/app/contextMenuDetail'
import {calculateAge} from '@shared/age'
import {normalizeCategoryKind} from '@shared/categoryKind'
import {
  clearMediaTagDrag,
  writeMediaTagDragPayload,
} from '@/utils/mediaTagDrag'
import {writeSessionFocusTagsDrag} from '@/utils/sessionFocusDrag'
import {
  formatMeasurementDisplay,
  normalizeMeasurementUnit,
} from '@/utils/measurementUnits'
import {
  groupByPinnedAssignmentOrder,
  sortByPinnedAssignmentOrder,
  sortPinnedAssignmentItems,
} from '@/utils/pinnedMetaOrder'
import type {ItemsPageType, ItemContextMenuEntry, PresetMetaProps} from '@/types/itemsPage'
import type { RemoveTagFromItemPayload } from '@shared/api/responses'
import type {AssignedMeta, MediaItem, Meta, Tag, ItemTagRef, ItemValueRef} from '@/types/stores'

/** Max chips shown on cards before a "+N" toggle appears. */
const CHIP_COLLAPSE_LIMIT = 12
const CATEGORY_CHIP_COLLAPSE_LIMIT = 3

type PinnedMetaAssignment = AssignedMeta

type TagWithMeta = Tag & { meta: Meta; metaId: number; fromFolder?: boolean }

type ValueWithMeta = Meta & { value: unknown }

type PinnedCategory =
  | { kind: 'tags'; metaId: number; items: TagWithMeta[]; name?: string; meta?: { name?: string } }
  | { kind: 'values'; metaId: number; items: ValueWithMeta[]; name?: string; meta?: { name?: string } }

type PinnedFlatEntry =
  | { kind: 'tag'; metaId: number; data: TagWithMeta; name?: string; meta?: { name?: string } }
  | { kind: 'value'; metaId: number; data: ValueWithMeta; name?: string; meta?: { name?: string } }

interface RemoveTagPayload extends RemoveTagFromItemPayload {}

const router = useRouter()

const props = withDefaults(defineProps<{
  item: MediaItem | Tag
  tags?: ItemTagRef[]
  values?: ItemValueRef[]
  type: ItemsPageType | string
  mutedTags?: boolean
  tagPage?: boolean
  isShowAll?: boolean
  showPreset?: boolean
  assignment?: PinnedMetaAssignment[]
  /** Always render grouped rows (name + chips), regardless of the card setting. */
  grouped?: boolean
  /** Limit grouped/flat output to tag fields or value fields (preset meta goes with values). */
  kind?: 'all' | 'tags' | 'values'
  /** Chips shown before the "+N" toggle; cards pass a size/aspect-aware value. */
  collapseLimit?: number
}>(), {
  grouped: false,
  kind: 'all',
  tags: () => [],
  values: () => [],
  tagPage: false,
  isShowAll: false,
  showPreset: true,
  assignment: () => [],
})

const presetMetaProps: PresetMetaProps = {
  get type() { return props.type },
  get item() { return props.item },
  get isShowAll() { return props.isShowAll },
  get showPreset() { return props.showPreset },
}

const {preset_meta: presetMetaSource} = usePresetMeta(presetMetaProps)
const preset_meta = computed(() => (props.kind === 'tags' ? [] : presetMetaSource.value))
// The tag page shows media counts per type under the tag name; a total here would repeat them.
const tagPagePresetMeta = computed(() => preset_meta.value.filter((meta) => meta.name !== 'numberOfMedia'))

const settingsStore = useSettingsStore()
const appStore = useAppStore()
const contextMenuStore = useContextMenu()
const dialogsStore = useDialogsStore()
const itemsStore = useItemsStore()
const notificationsStore = useNotificationsStore()
const scraperStore = useScraperStore()

const listSync = useItemsListSync()
const filtersController = useItemsFiltersController()
const sessionFocusStore = useSessionFocusStore()
const {toggleInTray} = useSessionFocusActions()

const itemRating = computed((): number | undefined => {
  const rating = props.item.rating
  return typeof rating === 'number' ? rating : undefined
})

/** Tag country (stored as a delimited string); shown only when the parent meta has the country field enabled. */
const tagCountries = computed((): string[] => {
  if (props.type !== 'tag' || props.kind === 'tags') return []
  const tag = props.item as Tag & { country?: unknown; metaId?: number }
  const parent = tag.metaId != null ? appStore.metaById.get(tag.metaId) : undefined
  if (!parent?.country) return []
  return parseCountries(typeof tag.country === 'string' ? tag.country : undefined)
})

/** Birth date field of this tag's category when the category is marked as people. */
const personBirthMetaId = computed((): number | null => {
  if (props.type !== 'tag' || props.kind === 'tags') return null
  const categoryId = (props.item as Tag & {metaId?: number}).metaId
  const category = categoryId != null ? appStore.metaById.get(categoryId) : undefined
  if (!category || normalizeCategoryKind(category.categoryKind) !== 'person') return null
  return Number(category.birthDateMetaId) || null
})

const personAge = computed((): number | null => {
  const birthMetaId = personBirthMetaId.value
  if (!birthMetaId) return null
  const entry = (props.values || []).find(v => Number(v?.metaId) === birthMetaId)
  return calculateAge(entry?.value)
})

const defaultMetaChipVariant = computed((): ChipVariant | undefined =>
  toChipVariant(settingsStore.default_meta_chip_variant),
)

const getMetaChipLabel = (meta?: Meta): boolean | undefined => {
  const label = meta?.chipLabel
  return typeof label === 'boolean' ? label : undefined
}

const canDragTag = (tag: TagWithMeta): boolean => {
  return !tag.fromFolder && Number(tag.id) > 0 && Number(tag.metaId) > 0
    && (props.type === 'media' || props.type === 'tag')
}

const featureHintAttr = computed((): string | undefined => {
  if (props.type !== 'media') return undefined
  const hasDraggableTag = (props.tags || []).some((entry) => !entry.fromFolder && Number(entry.tagId) > 0)
  return hasDraggableTag ? 'drag-tags' : undefined
})

const onTagDragStart = (event: DragEvent, tag: TagWithMeta): void => {
  if (!canDragTag(tag)) {
    event.preventDefault()
    return
  }
  hideHoverImage()
  const focusTag = {
    tagId: Number(tag.id),
    metaId: Number(tag.metaId),
    name: String(tag.name || ''),
    icon: tag.meta?.icon ? String(tag.meta.icon) : null,
    color: tag.color ? String(tag.color) : null,
  }
  if (props.type === 'tag') {
    const ok = writeSessionFocusTagsDrag(event, [focusTag])
    if (!ok) event.preventDefault()
    return
  }
  const ok = writeMediaTagDragPayload(event, {
    tagId: focusTag.tagId,
    metaId: focusTag.metaId,
    sourceMediaId: Number(props.item.id),
    name: focusTag.name,
    icon: focusTag.icon,
    color: focusTag.color,
  })
  if (!ok) {
    event.preventDefault()
    return
  }
  if (event.dataTransfer) {
    event.dataTransfer.dropEffect = 'copy'
  }
}

const onTagDragEnd = (): void => {
  clearMediaTagDrag()
}

// Translated once per card, not once per chip per render.
const tagFromFolderTitle = computed(() => translate('items.tag_from_folder', {}, toLocale(settingsStore.locale)))
const tagDragHintTitle = computed(() => translate('items.drag_tag_hint', {}, toLocale(settingsStore.locale)))

const getTagChipBind = (tag: TagWithMeta) => {
  const muted = props.mutedTags && settingsStore.mute_card_tag_colors !== '0'
  const variant: ChipVariant = tag.fromFolder
    ? 'tonal'
    : (toChipVariant(tag.meta?.chipVariant) ?? 'flat')
  const color = resolveTagChipColor(tag.meta?.color, tag.color)
  const colored = Boolean(color)
  const light = colored && isNearWhiteColor(color)
  const textColor = colored ? getTagChipTextColor(color, variant) : undefined
  const fromFolderTitle = tag.fromFolder ? tagFromFolderTitle.value : undefined
  const dragTitle = canDragTag(tag) ? tagDragHintTitle.value : undefined

  return {
    variant: muted ? 'flat' : variant,
    color: muted ? undefined : color,
    style: muted
      ? {'--card-tag-accent': color || 'rgb(var(--v-theme-on-surface))'}
      : textColor ? {color: textColor} : undefined,
    label: getMetaChipLabel(tag.meta),
    title: fromFolderTitle || dragTitle || tag.name || undefined,
    prependIcon: tag.fromFolder ? 'mdi-folder-outline' : undefined,
    class: [
      muted ? 'tag-chip--muted' : undefined,
      colored ? 'tag-chip--colored' : undefined,
      light && !muted ? 'tag-chip--light' : undefined,
      tag.fromFolder ? 'tag-chip--from-folder' : undefined,
    ].filter(Boolean).join(' ') || undefined,
  }
}

/**
 * Custom value metas (e.g. custom ratings) get the same colors as tag chips
 * that have no color (muted surface tint, regular text). Shape stays as before.
 */
const getValueChipBind = (_meta: Meta) => {
  const muted = props.mutedTags && settingsStore.mute_card_tag_colors !== '0'
  return {
    label: settingsStore.show_default_meta_label == '1',
    variant: muted ? 'flat' as ChipVariant : (toChipVariant(_meta?.chipVariant) ?? 'tonal'),
    style: muted ? {'--card-tag-accent': 'rgb(var(--v-theme-on-surface))'} : undefined,
    class: muted ? 'tag-chip--muted' : undefined,
  }
}

/** Tag page shows every chip (tags, values, country, presets) in one look: no per-meta color/variant/shape. */
const tagPageChipBind = {variant: 'tonal' as ChipVariant, label: false, class: 'tag-page-chip'}

const getTagChipPrependIcon = (tag: TagWithMeta): string | undefined => {
  if (tag.fromFolder) return 'mdi-folder-outline'
  return tag.meta?.icon ? `mdi-${tag.meta.icon}` : undefined
}

const onTagHover = (event: MouseEvent | KeyboardEvent, tag: TagWithMeta): void => {
  if (!(event instanceof MouseEvent)) return
  showHoverImage(event, tag.metaId ?? null, tag.id, 'tag', {
    label: tag.name,
    imageAspectRatio: tag.meta.imageAspectRatio,
  })
}

const isGrouped = computed(() =>
  settingsStore.group_chips_in_card_description === '1' || props.tagPage || props.grouped
)

const usePinnedMetaIdKey = computed(() =>
  props.type === 'tag' || itemsStore.type === 'tag' || props.tagPage
)

const assignmentRows = computed(() => {
  if (props.assignment?.length) {
    return sortPinnedAssignmentItems(props.assignment)
  }
  return itemsStore.sortedAssigned
})

/** Chip labels are single-line; keep newlines readable without wrapping the chip. */
/** Tag page: custom rating metas read as "4 / 5" (value out of the configured maximum). */
const formatTagPageValue = (meta: ValueWithMeta): string => {
  const text = formatMetaValue(meta)
  // The birth date field also shows the age next to the date: "1992-09-12 · 34".
  if (personAge.value != null && Number(meta.id) === personBirthMetaId.value) {
    return `${text} · ${personAge.value}`
  }
  if (meta.type !== 'rating') return text
  return `${text} / ${meta.ratingMax || 5}`
}

const formatMetaValue = (meta: ValueWithMeta): string => {
  const unit = normalizeMeasurementUnit(meta.measurementUnit)
  return formatMeasurementDisplay(meta.value, unit).replace(/\r\n|\r|\n/g, ' ')
}

const tagItems = computed((): TagWithMeta[] => {
  // Access via store (not a destructured snapshot) so getTags() replacements stay reactive.
  // Map lookups, not find(): every card runs this for every chip.
  const metaById = appStore.metaById
  const tagsById = appStore.tagsById
  if (!metaById.size || !tagsById.size || !props.tags?.length) return []

  const result = props.tags
    .map((i): TagWithMeta | null => {
      if (!i) return null
      const meta = i.metaId != null ? metaById.get(i.metaId) : undefined
      const tag = tagsById.get(i.tagId)
      const metaId = i.metaId ?? tag?.metaId ?? meta?.id
      if (!tag || !meta || metaId == null) return null
      return {...tag, meta, metaId, fromFolder: Boolean(i.fromFolder)}
    })
    .filter((tag): tag is TagWithMeta => tag !== null && !!tag.meta && !!tag.id)
    .filter(tag => checkShow(tag.metaId))

  if (result.length === 0) return []

  return sortByPinnedAssignmentOrder(
    result,
    assignmentRows.value,
    (tag) => tag.metaId,
    {usePinnedMetaId: usePinnedMetaIdKey.value},
  )
})

const tagGroups = computed(() =>
  groupByPinnedAssignmentOrder(groupBy(tagItems.value, 'metaId'), assignmentRows.value, {
    usePinnedMetaId: usePinnedMetaIdKey.value,
  }),
)

const valueItems = computed((): ValueWithMeta[] => {
  const metaById = appStore.metaById
  if (!metaById.size || !props.values?.length) return []

  const result = props.values
    .map((i): ValueWithMeta | null => {
      if (!i) return null
      // Skip blank stored values so cards don't render empty chips.
      if (i.value == null || i.value === '') return null
      const meta = i.metaId != null ? metaById.get(i.metaId) : undefined
      return meta ? {...meta, value: i.value} : null
    })
    .filter((meta): meta is ValueWithMeta => meta !== null && !!meta.id)
    .filter(meta => checkShow(meta.id))

  if (result.length === 0) return []

  return sortByPinnedAssignmentOrder(
    result,
    assignmentRows.value,
    (value) => value.id,
    {usePinnedMetaId: usePinnedMetaIdKey.value},
  )
})

const valueGroups = computed(() =>
  groupByPinnedAssignmentOrder(groupBy(valueItems.value, 'id'), assignmentRows.value, {
    usePinnedMetaId: usePinnedMetaIdKey.value,
  }),
)

const pinnedCategoriesComputed = computed((): PinnedCategory[] => {
  const categories: PinnedCategory[] = [
    ...(props.kind === 'values' ? [] : tagGroups.value).map((items): PinnedCategory => ({
      kind: 'tags',
      metaId: items[0].metaId,
      items,
    })),
    ...(props.kind === 'tags' ? [] : valueGroups.value).map((items): PinnedCategory => ({
      kind: 'values',
      metaId: items[0].id,
      items,
    })),
  ]

  return sortByPinnedAssignmentOrder(
    categories,
    assignmentRows.value,
    (category) => category.metaId,
    {usePinnedMetaId: usePinnedMetaIdKey.value},
  )
})

const pinnedFlatComputed = computed((): PinnedFlatEntry[] => {
  const items: PinnedFlatEntry[] = [
    ...(props.kind === 'values' ? [] : tagItems.value).map((tag): PinnedFlatEntry => ({kind: 'tag', metaId: tag.metaId, data: tag})),
    ...(props.kind === 'tags' ? [] : valueItems.value).map((value): PinnedFlatEntry => ({kind: 'value', metaId: value.id, data: value})),
  ]

  return sortByPinnedAssignmentOrder(
    items,
    assignmentRows.value,
    (entry) => entry.metaId,
    {usePinnedMetaId: usePinnedMetaIdKey.value},
  )
})

type TagPageGroupKey = 'categories' | 'numbers' | 'dates' | 'ratings' | 'other'

const TAG_PAGE_GROUP_ORDER: TagPageGroupKey[] = ['categories', 'numbers', 'dates', 'ratings', 'other']

const tagPageGroupKey = (category: PinnedCategory): TagPageGroupKey => {
  if (category.kind === 'tags') return 'categories'
  switch (category.items[0]?.type) {
    case 'number': return 'numbers'
    case 'date': return 'dates'
    case 'rating': return 'ratings'
    default: return 'other'
  }
}

/** Tag page: pinned fields grouped by kind; the pinned order is kept inside each group. */
const tagPageGroups = computed(() => {
  const buckets = new Map<TagPageGroupKey, PinnedCategory[]>()
  for (const category of pinnedCategoriesComputed.value) {
    const key = tagPageGroupKey(category)
    const list = buckets.get(key)
    if (list) list.push(category)
    else buckets.set(key, [category])
  }
  return TAG_PAGE_GROUP_ORDER
    .filter(key => buckets.has(key))
    .map(key => ({key, categories: buckets.get(key) as PinnedCategory[]}))
})

const collapsedGroups = ref<string[]>([])

const toggleGroup = (key: string): void => {
  collapsedGroups.value = collapsedGroups.value.includes(key)
    ? collapsedGroups.value.filter(k => k !== key)
    : [...collapsedGroups.value, key]
}

const copyFieldValue = (meta: ValueWithMeta): void => {
  void copyToClipboard(formatTagPageValue(meta), {
    successText: translate('common.copied', {}, toLocale(settingsStore.locale)),
  })
}

const chipsExpanded = ref(false)

watch(() => props.item.id, () => {
  chipsExpanded.value = false
})

const collapseEnabled = computed(() => !props.tagPage && !props.isShowAll)

const chipLimit = computed((): number => {
  const limit = Math.floor(Number(props.collapseLimit))
  return limit > 0 ? limit : CHIP_COLLAPSE_LIMIT
})

const totalChipCount = computed((): number => {
  if (isGrouped.value) {
    return preset_meta.value.length
      + pinnedCategoriesComputed.value.reduce((sum, category) => sum + category.items.length, 0)
  }
  return preset_meta.value.length + pinnedFlatComputed.value.length
})

const collapsedFlatEntries = computed(() => limitCardMetaEntries(
  pinnedFlatComputed.value,
  Math.max(0, chipLimit.value - preset_meta.value.length),
  CATEGORY_CHIP_COLLAPSE_LIMIT,
  entry => `${entry.kind}_${entry.metaId}`,
))

const hiddenChipCount = computed(() => totalChipCount.value
  - Math.min(preset_meta.value.length, chipLimit.value)
  - collapsedFlatEntries.value.length,
)

const needsCollapse = computed(() => collapseEnabled.value && hiddenChipCount.value > 0)
const isChipsCollapsed = computed(() => needsCollapse.value && !chipsExpanded.value)

const visiblePresetMeta = computed(() => {
  if (!isChipsCollapsed.value) return preset_meta.value
  return preset_meta.value.slice(0, chipLimit.value)
})

const visibleFlatEntries = computed((): PinnedFlatEntry[] =>
  isChipsCollapsed.value ? collapsedFlatEntries.value : pinnedFlatComputed.value,
)

const visibleCategories = computed((): PinnedCategory[] => {
  if (!isChipsCollapsed.value) return pinnedCategoriesComputed.value

  const counts = new Map<number, number>()
  for (const entry of collapsedFlatEntries.value) {
    counts.set(entry.metaId, (counts.get(entry.metaId) ?? 0) + 1)
  }
  return pinnedCategoriesComputed.value.flatMap((category): PinnedCategory[] => {
    const count = counts.get(category.metaId) ?? 0
    if (!count) return []
    if (category.kind === 'tags') return [{...category, items: category.items.slice(0, count)}]
    return [{...category, items: category.items.slice(0, count)}]
  })
})

const collapseToggleLabel = computed((): string => {
  const locale = toLocale(settingsStore.locale)
  if (chipsExpanded.value) {
    return translate('items.chips_show_less', {}, locale)
  }
  return translate('items.chips_show_more', {count: hiddenChipCount.value}, locale)
})

const toggleChipsExpanded = (): void => {
  chipsExpanded.value = !chipsExpanded.value
}

const checkShow = (metaId: number): boolean => {
  if (props.tagPage || props.isShowAll) {
    return true
  }
  // Prefer explicit assignment (hover cards, tag page) over the current list page.
  const assigned = assignmentRows.value
  const tagName: 'metaId' | 'pinnedMetaId' = usePinnedMetaIdKey.value ? 'pinnedMetaId' : 'metaId'
  const x = assigned.findIndex((i) => i[tagName] == metaId)
  if (x > -1) {
    return assigned[x].show === true || assigned[x].show == 1
  }
  return false
}

const getPath = (tag: TagWithMeta): string => {
  const mediaTypeId = itemsStore.environment?.media_type_id || getDefaultMediaTypeId(appStore.mediaTypes)
  return "/tag?metaId=" + tag.metaId + "&tagId=" + tag.id + "&mediaTypeId=" + mediaTypeId
}

const openTagPage = (tag: TagWithMeta): void => {
  hideHoverImage()
  const url = getPath(tag)
  if (url === router.currentRoute.value.fullPath) return
  router.push(url)
}

const openNewTab = (tag: TagWithMeta): void => {
  typedApi.createTab({
    name: tag.name,
    icon: tag.meta.icon,
    url: '/tag',
    tagId: tag.id,
    mediaTypeId: itemsStore.environment?.media_type_id || getDefaultMediaTypeId(appStore.mediaTypes),
    metaId: tag.metaId,
  })
    .then(() => {
      void reloadTabsCatalog()
    })
    .catch((e) => {
      console.error(e)
      void notifyRequestError(e)
    })
}

const removeTag = (tag: TagWithMeta): void => {
  const data: RemoveTagPayload = {
    tagId: tag.id,
  }

  if (props.type === 'media') {
    data.mediaId = props.item.id
  } else if (props.type === 'tag') {
    data.parentTagId = props.item.id
  } else return

  typedApi.removeTagFromItem(props.type, data)
    .then(() => {
      itemsStore.removeTagFromItem({
        itemId: props.item.id,
        tagId: tag.id,
      })

      listSync.getItemsFromDb({
        ids: [props.item.id],
        type: props.type,
      })

      if (props.type === 'tag') {
        void refreshPageTag()
      }
    })
    .catch((e) => {
      console.error(e)
      void notifyRequestError(e)
    })
}

const filterByTag = (tag: TagWithMeta): void => {
  const filter_new = getFilterObject({
    param: tag.metaId,
    type: "array",
    cond: "in all",
    lock: false,
    val: [tag.id],
  })

  itemsStore.filters.push(filter_new)

  setTimeout(() => {
    void filtersController.apply()
  }, 0)
}

const autoScrapeTpdbTag = async (tag: TagWithMeta): Promise<void> => {
  const meta = tag.meta
  if (!meta) return

  const locale = toLocale(settingsStore.locale)
  const t = (key: string, params: Record<string, string | number> = {}) =>
    translate(key, params, locale)

  dialogsStore.process.show = true
  dialogsStore.process.text = t('scraper.auto_scrape_in_progress', {name: tag.name || ''})

  try {
    const result = await scraperStore.autoScrapeTag({tag, meta})
    if (result.success) {
      notificationsStore.setNotification({
        type: 'success',
        title: t('scraper.auto_scrape_done'),
        text: result.performerName || tag.name || '',
      })
      refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.id, tag.id)
      listSync.getItemsFromDb({ids: [tag.id], type: 'tag'})
      void reloadTagsCatalog()
    } else {
      notifyPerformerAutoScrapeFailure({
        result,
        meta,
        t,
      })
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const autoScrapeStudioTagMenu = async (tag: TagWithMeta): Promise<void> => {
  const meta = tag.meta
  if (!meta) return

  const locale = toLocale(settingsStore.locale)
  const t = (key: string, params: Record<string, string | number> = {}) =>
    translate(key, params, locale)

  dialogsStore.process.show = true
  dialogsStore.process.text = t('scraper.auto_scrape_in_progress', {name: tag.name || ''})

  try {
    const result = await autoScrapeStudioTag({tag, meta})
    if (result.success) {
      notificationsStore.setNotification({
        type: 'success',
        title: t('scraper.auto_scrape_done'),
        text: result.siteName || tag.name || '',
      })
      refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.id, tag.id)
      listSync.getItemsFromDb({ids: [tag.id], type: 'tag'})
      void reloadTagsCatalog()
    } else {
      notifyStudioAutoScrapeFailure({
        result,
        t,
      })
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const autoScrapeTmdbTag = async (tag: TagWithMeta): Promise<void> => {
  const meta = tag.meta
  if (!meta) return

  const locale = toLocale(settingsStore.locale)
  const t = (key: string, params: Record<string, string | number> = {}) =>
    translate(key, params, locale)

  dialogsStore.process.show = true
  dialogsStore.process.text = t('tmdb.auto_scrape_in_progress', {name: tag.name || ''})

  try {
    const result = await autoScrapeTmdbPersonTag({
      tag,
      meta,
      dbPath: appStore.dbPath,
    })
    notificationsStore.setNotification({
      type: result.success
        ? (result.error === 'image_failed' ? 'warning' : 'success')
        : result.error === 'not_found' ? 'warning' : 'error',
      title: t(
        result.success
          ? (result.error === 'image_failed' ? 'tmdb.auto_scrape_image_failed' : 'tmdb.auto_scrape_done')
          : 'tmdb.auto_scrape_failed',
      ),
      text: result.personName || tag.name || '',
    })
    if (result.success) {
      refreshTagThumbDisplay(itemsStore, appStore.dbPath, meta.id, tag.id)
      listSync.getItemsFromDb({ids: [tag.id], type: 'tag'})
      void reloadTagsCatalog()
    }
  } finally {
    dialogsStore.process.show = false
    dialogsStore.process.text = null
  }
}

const showMenu = (e: MouseEvent | KeyboardEvent, tag: TagWithMeta): void => {
  hideHoverImage()
  // The menu grows the tag card out of this chip; currentTarget is only set during dispatch.
  const anchorRect = anchorRectFromEvent(e)

  const locale = toLocale(settingsStore.locale)
  const t = (key: string, params: Record<string, string | number> = {}) => translate(key, params, locale)
  const clientX = e instanceof MouseEvent ? e.clientX : 0
  const clientY = e instanceof MouseEvent ? e.clientY : 0

  const canTpdbAutoScrape = isAdultUiAvailable() && Boolean(tag.meta?.scraper)
  const canStudioAutoScrape = isAdultUiAvailable()
    && isStudioCategory(tag.meta, [
      ...assignmentRows.value,
      ...itemsStore.sortedAssigned,
    ])
  const canTmdbAutoScrape = isTmdbUiAvailable()
    && isTmdbPersonCategory(tag.meta, [
      ...assignmentRows.value,
      ...itemsStore.sortedAssigned,
    ])

  const contextMenu: ItemContextMenuEntry[] = [
    {
      name: t('context_menu.edit_tag'),
      type: "item",
      icon: "pencil",
      action: () => {
        const meta = appStore.getMetaById(tag.metaId)
        if (meta) dialogsStore.editTag(tag, meta)
      },
    },
    {
      name: t('context_menu.copy_tag'),
      type: 'item',
      icon: 'content-copy',
      action: () => {
        void copyToClipboard(String(tag.name ?? ''), {
          successText: t('common.copied'),
        })
      },
    },
  ]

  if (canPickTagColorFromImage({tagId: tag.id, metaId: tag.metaId, colorsEnabled: tag.meta?.color}, appStore.dbPath)) {
    contextMenu.push({
      name: t('meta.settings.color_from_image'),
      type: 'item',
      icon: 'eyedropper',
      action: () => {
        void applyTagColorFromMainImage(
          {tagId: tag.id, metaId: tag.metaId, colorsEnabled: tag.meta?.color},
          appStore.dbPath,
          t,
          () => listSync.getItemsFromDb({ids: [tag.id], type: 'tag'}),
        )
      },
    })
  }

  const inTray = sessionFocusStore.hasTag(Number(tag.id))
  contextMenu.push({
    name: inTray ? t('session_focus.remove_from_tray') : t('session_focus.add_to_tray'),
    type: 'item',
    icon: inTray ? 'bullseye-arrow' : 'bullseye',
    action: () => {
      toggleInTray({
        tagId: Number(tag.id),
        metaId: Number(tag.metaId),
        name: String(tag.name || ''),
        icon: tag.meta?.icon ? String(tag.meta.icon) : null,
        color: tag.color ? String(tag.color) : null,
      })
    },
  })

  if (canTpdbAutoScrape || canStudioAutoScrape || canTmdbAutoScrape) {
    contextMenu.push({type: 'divider'})
    if (canTpdbAutoScrape) {
      contextMenu.push({
        name: t('context_menu.auto_scrape'),
        type: 'item',
        icon: 'cloud-download',
        disabled: scraperStore.autoScrapeInProgress,
        action: () => {
          void autoScrapeTpdbTag(tag)
        },
      })
    }
    if (canStudioAutoScrape) {
      contextMenu.push({
        name: t('context_menu.auto_scrape'),
        type: 'item',
        icon: 'cloud-download',
        action: () => {
          void autoScrapeStudioTagMenu(tag)
        },
      })
    }
    if (canTmdbAutoScrape) {
      contextMenu.push({
        name: t('context_menu.tmdb_auto_scrape'),
        type: 'item',
        icon: 'movie-search-outline',
        action: () => {
          void autoScrapeTmdbTag(tag)
        },
      })
    }
  }

  contextMenu.push(
    {type: 'divider'},
    {
      name: t('context_menu.filter_by_tag'),
      type: "item",
      icon: "filter",
      action: () => {
        filterByTag(tag)
      },
    },
    {type: 'divider'},
    {
      name: t('context_menu.open_page'),
      type: "item",
      icon: "open-in-app",
      disabled: getPath(tag) == router.currentRoute.value.fullPath,
      action: () => {
        const url = getPath(tag)
        router.push(url)
      },
    },
    {
      name: t('context_menu.open_in_new_tab'),
      type: "item",
      icon: "tab",
      action: () => {
        openNewTab(tag)
      },
    },
    {type: 'divider'},
    tag.fromFolder
      ? {
        name: t('items.tag_from_folder'),
        type: 'item',
        icon: 'folder-outline',
        disabled: true,
        action: undefined,
      }
      : {
        name: t('items.unassign_tag'),
        type: 'item',
        icon: 'close',
        color: 'error',
        action: () => {
          removeTag(tag)
        },
      },
  )

  contextMenuStore.showContextMenu({
    x: clientX,
    y: clientY,
    content: contextMenu,
    tagMeta: tag,
    targetItemId: props.item.id,
    targetNestedTagId: tag.id,
    anchorRect,
  })
}
</script>

<style scoped>
/* The flag lib uses negative margins + scale; pin it to the center of a fixed box instead. */
.tag-country-flag {
  position: relative;
  display: inline-block;
  width: 26px;
  height: 20px;
  flex: none;
}
.tag-country-flag :deep(.flag) {
  position: absolute;
  left: 50%;
  top: 50%;
  margin: 0 !important;
  border-radius: 4px;
  transform: translate(-50%, calc(-50% - 1px)) scale(0.5) !important;
}
.tag-chip--from-folder {
  opacity: 0.92;
  border-style: dashed !important;
}

.v-chip.tag-chip--muted {
  background: color-mix(in srgb, rgb(var(--v-theme-surface)), var(--card-tag-accent) 10%) !important;
  color: rgb(var(--v-theme-on-surface)) !important;
  opacity: 1;
}

.v-chip.tag-chip--muted.tag-chip--colored {
  background: color-mix(in srgb, rgb(var(--v-theme-surface)), var(--card-tag-accent) var(--card-tag-color-share, 32%)) !important;
}

:global(.v-theme--dark) {
  --card-tag-color-share: 36%;
}

.nested-tag-chip-wrap--draggable {
  cursor: grab;
}

.nested-tag-chip-wrap--draggable:active {
  cursor: grabbing;
}
</style>
