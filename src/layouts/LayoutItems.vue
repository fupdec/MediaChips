<template>
  <v-container
    ref="container"
    class="items-layout-container"
  >

    <PageControlDeck
      id="items-control-deck"
      :icon="ITEMS.icon"
      :title="pageTitle"
      :panel-open="filtersPanelOpen || toolbarStore.appearance.show"
      @close-panels="closeDeckPanels"
    >
      <template v-if="shownTotal > 0 || shownFilesize" #badges>
        <span
          v-if="shownTotal > 0"
          class="items-page-header__meta"
        >
          <i18n-t
            v-if="shownTotal != shownTotalInDb"
            keypath="tasks_text.of_total"
            tag="span"
            scope="global"
          >
            <template #completed><AnimatedNumber :value="shownTotal"/></template>
            <template #total><AnimatedNumber :value="shownTotalInDb"/></template>
          </i18n-t>
          <AnimatedNumber v-else :value="shownTotal"/>
        </span>
        <span
          v-if="shownFilesize"
          class="items-page-header__meta"
        >
          <AnimatedNumber :value="shownFilesize" :format="getReadableFileSize"/>
        </span>
      </template>

      <template #controls="{inAppBar, labels, togglePanel, panelActive}">
        <ToolbarSort :compact="inAppBar || itemsStore.isSelect && (settledGridWidth || 0) < 800" :labeled="labels"/>

        <!-- On a phone the rarer controls share one button, so the page title keeps its room.
             Eager: ToolbarGroupBy also resets a grouping the page does not support. -->
        <v-menu
          v-if="deckMoreMenu"
          v-model="deckMoreOpen"
          eager
          :close-on-content-click="false"
          :transition="false"
          location="bottom end"
        >
          <template #activator="{props: menuProps}">
            <v-btn
              v-bind="menuProps"
              :aria-label="t('appbar.buttons.more')"
              color="primary"
              :variant="isGrouped || toolbarStore.appearance.show ? 'flat' : 'tonal'"
              size="small"
              icon
            >
              <v-icon size="18">mdi-dots-horizontal</v-icon>
            </v-btn>
          </template>
          <v-card class="pa-3" rounded="lg" width="280">
            <ToolbarGroupBy/>
            <v-btn
              class="mt-2"
              block
              color="primary"
              variant="tonal"
              prepend-icon="mdi-tune-variant"
              @click="openCustomizationFromMenu"
            >
              {{ t('appbar.buttons.customize') }}
            </v-btn>
          </v-card>
        </v-menu>

        <ToolbarGroupBy
          v-else
          compact
          :labeled="labels"
          class="items-control-deck__group-by-icon"
        />

        <!-- A wide app bar shows full buttons there, like its own ones. -->
        <AppBarButton
          v-if="labels"
          :action="() => { toolbarStore.appearance.show = togglePanel(toolbarStore.appearance.show) }"
          :text="t('appbar.buttons.customize')"
          icon="tune-variant"
          :active="panelActive(toolbarStore.appearance.show)"
        />
        <v-btn
          v-else-if="!deckMoreMenu"
          :aria-label="t('appbar.buttons.customize')"
          @click="toolbarStore.appearance.show = togglePanel(toolbarStore.appearance.show)"
          v-tooltip:top="t('appbar.buttons.customize')"
          color="primary"
          :variant="panelActive(toolbarStore.appearance.show) ? 'flat' : 'tonal'"
          size="small"
          icon
        >
          <v-icon size="18">mdi-tune-variant</v-icon>
        </v-btn>

        <AppBarButton
          v-if="labels"
          :action="() => { appStore.filters.visible = togglePanel(filtersPanelOpen) }"
          :text="t('appbar.buttons.filter')"
          icon="filter-outline"
          :badge="activeFiltersCount"
          :active="panelActive(filtersPanelOpen)"
          hotkey="f"
        />
        <v-btn
          v-else
          @click="appStore.filters.visible = togglePanel(filtersPanelOpen)"
          color="primary"
          :variant="panelActive(filtersPanelOpen) ? 'flat' : 'tonal'"
          size="small"
          icon
          :aria-label="activeFiltersCount ? `${t('appbar.buttons.filter')} (${activeFiltersCount})` : t('appbar.buttons.filter')"
        >
          <v-badge
            v-if="activeFiltersCount > 0"
            :content="activeFiltersCount"
            :dot="inAppBar"
            :location="inAppBar ? 'bottom end' : 'top end'"
            :offset-x="inAppBar ? -4 : 0"
            :offset-y="inAppBar ? -4 : 0"
            color="secondary"
            :floating="!inAppBar"
          >
            <v-icon size="18">mdi-filter-outline</v-icon>
          </v-badge>
          <v-icon v-else size="18">mdi-filter-outline</v-icon>
          <v-tooltip activator="parent" location="top">
            <span class="d-inline-flex align-center ga-2">
              <span>{{ t('appbar.buttons.filter') }}</span>
              <v-hotkey keys="f" variant="flat"/>
            </span>
          </v-tooltip>
        </v-btn>
      </template>

      <!-- No expand-transition: panels in the control deck open instantly. -->
        <div
          v-if="toolbarStore.appearance.show"
          id="items-control-deck-appearance"
          class="items-control-deck__appearance items-control-deck__section"
        >
          <div class="items-control-deck__appearance-close">
            <v-btn
              @click="toggleCustomization"
              size="x-small"
              icon
              variant="text"
              color="primary"
              :aria-label="t('common.close')"
            >
              <v-icon size="18">mdi-close</v-icon>
            </v-btn>
          </div>
          <ToolbarAppearance embedded/>
        </div>

      <div
        id="items-filters-top-host"
        class="items-filters-top-host items-control-deck__filters-host"
      ></div>
    </PageControlDeck>

    <!-- Quick filters are hidden by default: only active ones are shown here as
         removable chips. The full set lives inside the filters panel. -->
    <div
      v-if="!filtersPanelOpen && (letterFilter || colorFilter)"
      class="items-quick-active"
    >
      <button
        v-if="letterFilter"
        type="button"
        class="items-quick-active__chip"
        :aria-label="`${t('common.reset')}: ${letterFilter}`"
        v-tooltip:top="t('common.reset')"
        @click="letterFilter = null"
      >
        <span class="items-quick-active__letter">{{ letterFilter }}</span>
        <v-icon size="14">mdi-close</v-icon>
      </button>
      <button
        v-if="colorFilter"
        type="button"
        class="items-quick-active__chip"
        :aria-label="`${t('common.reset')}: ${colorFilter === TAG_COLOR_FILTER_NONE ? t('items.color_filter_none') : colorFilter}`"
        v-tooltip:top="t('common.reset')"
        @click="colorFilter = null"
      >
        <span
          class="items-color-filter__swatch items-quick-active__swatch"
          :class="{'items-color-filter__swatch--none': colorFilter === TAG_COLOR_FILTER_NONE}"
          :style="colorFilter === TAG_COLOR_FILTER_NONE ? undefined : {backgroundColor: colorFilter}"
        />
        <v-icon size="14">mdi-close</v-icon>
      </button>
    </div>

    <!-- Filters: top panel in the control deck; quick filters render inside it -->
    <Filters
      v-if="pageInitialized"
      :isReady="isFiltersReady"
      :quick-toggles="quickToggles"
    >
      <template
        v-if="!quickAllHidden"
        #quick
      >
        <SavedFilters
          v-if="showSavedChips"
          :label="t('filters.saved_short')"
        />
        <div
          v-if="showAlphabetBar || showColorFilterBar"
          class="items-quick-row"
        >
          <div
            v-if="showAlphabetBar"
            class="items-alphabet"
          >
            <button
              v-for="letter in visibleAlphabetLetters"
              :key="letter"
              type="button"
              class="items-alphabet__btn"
              :class="{
                'items-alphabet__btn--active': letterFilter === letter,
              }"
              @click="toggleLetterFilter(letter)"
            >
              {{ letter }}
            </button>
            <button
              v-if="alphabetHiddenCount"
              type="button"
              class="items-alphabet__btn items-alphabet__btn--more"
              :aria-expanded="alphabetExpanded ? 'true' : 'false'"
              @click="alphabetExpanded = !alphabetExpanded"
            >
              <template v-if="alphabetExpanded">
                <v-icon size="16">mdi-chevron-up</v-icon>
              </template>
              <template v-else>+{{ alphabetHiddenCount }}</template>
            </button>
          </div>

          <div
            v-if="showColorFilterBar"
            class="items-color-filter"
          >
            <button
              type="button"
              class="items-color-filter__swatch items-color-filter__swatch--none"
              :class="{'items-color-filter__swatch--active': colorFilter === TAG_COLOR_FILTER_NONE}"
              :aria-pressed="colorFilter === TAG_COLOR_FILTER_NONE ? 'true' : 'false'"
              :aria-label="t('items.color_filter_none')"
              v-tooltip:top="t('items.color_filter_none')"
              @click="toggleColorFilter(TAG_COLOR_FILTER_NONE)"
            />
            <button
              v-for="color in categoryTagColors"
              :key="color"
              type="button"
              class="items-color-filter__swatch"
              :class="{'items-color-filter__swatch--active': colorFilter === color}"
              :style="{backgroundColor: color}"
              :aria-pressed="colorFilter === color ? 'true' : 'false'"
              :aria-label="color"
              v-tooltip:top="color"
              @click="toggleColorFilter(color)"
            />
          </div>
        </div>
      </template>
    </Filters>

    <v-btn
      v-if="libraryRevealReturn"
      class="mb-2"
      variant="tonal"
      rounded="xl"
      @click="restoreLibraryRevealFilters"
    >
      {{ t('globalSearch.show_in_library_return_filters') }}
    </v-btn>

    <ItemsBrowseSkeleton
      v-if="loader.is_busy && !ITEMS.itemsOnPage.length"
      class="items-page-grid"
      :size="ITEMS.size"
      gap-size="auto"
      :view="ITEMS.view"
      :items-type="listItemType"
      :media-type="mediaType"
      :image-aspect-ratio="virtualCardAspectRatio"
    />

    <ItemsPaginationBar
      class="items-pagination--top"
      keyboard
      v-if="showPagination"
      :class="{ 'items-pagination--busy': loader.is_busy && !loader.quiet }"
      v-model:page="paginationPage"
      v-model:jump-page="jumpPageForPagination"
      :pages="pages"
      :total-visible="paginationTotalVisible"
      @change="changePage"
      @jump="jumpToPage"
    />

    <ItemsMasonryGrid
      v-if="pageInitialized && ITEMS.itemsOnPage.length && (isMasonryGrid || isSquaresGrid)"
      :key="`masonry-${itemsRenderKey}`"
      :items="renderedItems"
      :items-type="listItemType"
      :meta="meta"
      :media-type="mediaType"
      :reg="reg"
      :size="ITEMS.size"
      :view="ITEMS.view"
      gap-size="auto"
      :grid-classes="itemsGridClasses"
      :grid-layout-options="itemsGridLayoutOptions"
      :square-items="isSquaresGrid"
      class="items-page-grid"
      :class="{ 'items-page-grid--busy': gridRefetchBusy }"
      :aria-busy="gridRefetchBusy ? 'true' : undefined"
    />

    <ItemsVirtualGrid
      v-else-if="useVirtualGrid"
      ref="virtualGridRef"
      :key="`virtual-${itemsRenderKey}`"
      :items="ITEMS.itemsOnPage"
      :items-type="listItemType"
      :meta="meta"
      :media-type="mediaType"
      :reg="reg"
      :size="ITEMS.size"
      :view="ITEMS.view"
      gap-size="auto"
      :grid-classes="itemsGridClasses"
      :grid-layout-options="itemsGridLayoutOptions"
      :image-grid="isImageGrid"
      :wide-image="isWideImage"
      :line-grid="isLineGrid"
      :list-grid="isListGrid"
      :chips-grid="isChipsGrid"
      :image-aspect-ratio="virtualCardAspectRatio"
      :window-start="virtualWindowStart"
      :total-count="virtualTotalCount"
      class="items-page-grid"
      :class="{ 'items-page-grid--busy': gridRefetchBusy }"
      :aria-busy="gridRefetchBusy ? 'true' : undefined"
    >
      <template #after-data>
        <div
          v-if="infiniteScrollHasMore"
          class="infinite-loader-full-height"
          :aria-busy="showInfiniteLoader"
        >
          <div
            class="infinite-loader-slot"
            :class="{'infinite-loader-slot--active': showInfiniteLoader}"
          >
            <v-progress-circular
              v-if="showInfiniteLoader"
              indeterminate
              size="28"
              width="3"
              color="primary"
            />
          </div>
          <div
            v-intersect="infiniteIntersectOptions"
            class="infinite-scroll-sentinel"
            aria-hidden="true"
          />
        </div>
        <div
          v-else-if="infiniteScrollReachedEnd && mainScrollOverflowing"
          class="scroll-top-after-items"
        >
          <v-btn
            @click="scrollTop"
            color="primary"
            rounded
            variant="outlined"
          >
            <v-icon left>mdi-format-vertical-align-top</v-icon>
            {{ t('items.scroll_to_top') }}
          </v-btn>
        </div>
      </template>
    </ItemsVirtualGrid>

    <div
      v-else-if="pageInitialized && ITEMS.itemsOnPage.length"
      :key="`grid-${itemsRenderKey}`"
      ref="itemsGridRef"
      :class="[itemsGridClasses, { 'items-page-grid--busy': gridRefetchBusy }]"
      :style="itemsGridStyle"
      class="items-page-grid"
      :aria-busy="gridRefetchBusy ? 'true' : undefined"
    >
      <template v-if="groupedSections">
        <template v-for="section in groupedSections" :key="section.key">
          <div class="items-group-header">
            <span class="items-group-header__label">{{ section.label }}</span>
            <span class="items-group-header__count">{{ section.count ?? section.items.length }}</span>
            <button
              v-if="canOpenGroupFilter(section)"
              type="button"
              class="items-group-header__action"
              @click.stop="openGroupFilter(section)"
            >
              <v-icon size="18">mdi-filter-outline</v-icon>
              <span>{{ t('items.group_by_filter_action') }}</span>
            </button>
          </div>
          <!-- v-memo sits on the same element as its own v-for, which Vue supports; the rule only sees the outer section loop. -->
          <!-- eslint-disable vue/valid-v-memo -->
          <RetainedItem
            v-for="(i, x) in section.items"
            v-memo="[i.id, ITEMS.cardRevision[i.id], i.name, i.synonyms, i.bookmark, i.time, i.duration, i.views, i.viewedAt, i.favorite, i.rating, i.thumb, i.path, i.basename, i.color, i.tags, i.values, ITEMS.size, ITEMS.view, listItemType, itemsRenderKey, ITEMS.thumbRefreshKeys[i.id], retainDistantCards, retainedLayoutKey]"
            :key="String(i.id)"
            :item-id="i.id"
            :enabled="retainDistantCards"
            :layout-key="retainedLayoutKey"
          >
            <Item
              :type="listItemType"
              :item="i"
              :meta="meta"
              :media-type="mediaType"
              :reg="reg"
              :x="x"
            />
          </RetainedItem>
          <!-- eslint-enable vue/valid-v-memo -->
        </template>
      </template>
      <template v-else>
        <RetainedItem
          v-for="(i, x) in renderedItems"
          v-memo="[i.id, ITEMS.cardRevision[i.id], i.name, i.synonyms, i.bookmark, i.time, i.duration, i.views, i.viewedAt, i.favorite, i.rating, i.thumb, i.path, i.basename, i.color, i.tags, i.values, ITEMS.size, ITEMS.view, listItemType, itemsRenderKey, ITEMS.thumbRefreshKeys[i.id], retainDistantCards, retainedLayoutKey]"
          :key="String(i.id)"
          :item-id="i.id"
          :enabled="retainDistantCards"
          :layout-key="retainedLayoutKey"
        >
          <Item
            :type="listItemType"
            :item="i"
            :meta="meta"
            :media-type="mediaType"
            :reg="reg"
            :x="x"
          />
        </RetainedItem>
      </template>
    </div>

    <div
      v-if="!loader.is_busy && pageInitialized && ITEMS.itemsOnPage.length && infiniteScrollReachedEnd && !isRenderingCards && !useVirtualGrid && mainScrollOverflowing"
      class="scroll-top-after-items"
    >
      <v-btn
        @click="scrollTop"
        color="primary"
        rounded
        variant="outlined"
      >
        <v-icon left>mdi-format-vertical-align-top</v-icon>
        {{ t('items.scroll_to_top') }}
      </v-btn>
    </div>

    <ItemsPaginationBar
      class="items-pagination--bottom"
      v-if="showPagination"
      :class="{ 'items-pagination--busy': loader.is_busy && !loader.quiet }"
      v-model:page="paginationPage"
      v-model:jump-page="jumpPageForPagination"
      :pages="pages"
      :total-visible="paginationTotalVisible"
      @change="changePage"
      @jump="jumpToPage"
    />

    <div v-if="!loader.is_busy && pageInitialized && 0 == total && total == totalInDb"
      class="layout-img">
      <v-img src="/images/no-data.svg"
        max-height="40vh"
        class="my-4"
        contain></v-img>
      <div class="text-h6 mb-1">{{ t('empty_states.no_items_title') }}</div>
      <div class="text-medium-emphasis">
        {{ items_type === 'media'
          ? t('empty_states.choose_library_folder_hint')
          : t('empty_states.no_items_tags_hint') }}
      </div>
      <div
        v-if="items_type === 'media'"
        class="text-caption text-medium-emphasis mt-2"
      >
        {{ t('empty_states.choose_library_folder_privacy') }}
      </div>
      <div class="mt-4 d-flex justify-center flex-wrap ga-2">
        <v-btn
          v-if="items_type === 'media'"
          color="success"
          variant="flat"
          rounded="xl"
          size="large"
          :loading="choosingLibraryFolder"
          :disabled="choosingLibraryFolder"
          @click="onChooseLibraryFolder"
        >
          <v-icon start>mdi-folder-plus-outline</v-icon>
          {{ t('empty_states.choose_library_folder') }}
        </v-btn>
        <DialogMediaAdding
          v-if="items_type === 'media' && !xs"
          button-color="primary"
          button-size="large"
          button-variant="tonal"
        />
        <TagsAdd
          v-else-if="items_type === 'tag'"
          :meta_id="metaId"
          button-color="success"
          button-size="large"
          button-variant="flat"
        />
      </div>
    </div>

    <div v-if="!loader.is_busy && pageInitialized && 0 == total && total !== totalInDb"
      class="layout-img">
      <v-img :src="image_filters_no_results"
        max-height="40vh"
        class="my-4"
        contain></v-img>
      <div class="text-medium-emphasis mb-4">{{ t('empty_states.no_filter_results') }}</div>
      <FiltersChips
        v-if="showEmptyFilterChips"
        :filters="ITEMS.filters || []"
        class="mb-4 justify-center"
      />
      <div class="d-flex justify-center flex-wrap ga-2">
        <v-btn
          color="primary"
          variant="flat"
          rounded="xl"
          @click="clearAllFilters"
        >
          <v-icon start>mdi-filter-off</v-icon>
          {{ t('empty_states.clear_filters') }}
        </v-btn>
        <v-btn
          color="primary"
          variant="tonal"
          rounded="xl"
          @click="openFilters"
        >
          <v-icon start>mdi-filter</v-icon>
          {{ t('empty_states.edit_filters') }}
        </v-btn>
      </div>
    </div>

    <!-- Load the next batch when the end of the rendered list approaches. -->
    <div
      v-if="pageInitialized && ITEMS.itemsOnPage.length && !useVirtualGrid && (infiniteScrollHasMore || isRenderingCards)"
      class="infinite-loader-full-height"
      :aria-busy="showInfiniteLoader || isRenderingCards"
    >
      <!-- Fixed-height slot: keep height stable; show spinner while loading or queued. -->
      <div
        class="infinite-loader-slot"
        :class="{ 'infinite-loader-slot--active': showInfiniteLoader || isRenderingCards }"
      >
        <v-progress-circular
          v-if="showInfiniteLoader || isRenderingCards"
          indeterminate
          size="28"
          width="3"
          color="primary"
        />
      </div>

      <div
        v-if="!isRenderingCards"
        v-intersect="progressiveInfiniteIntersectOptions"
        class="infinite-scroll-sentinel"
        aria-hidden="true"
      />
    </div>

    <QuickActionButton v-if="SETTINGS.show_quick_action_button == '1'"/>

    <v-dialog
      v-model="dialogEditingPinnedMeta"
      @update:model-value="updatePinnedMeta"
      max-width="860"
      width="95vw"
      scrollable
    >
      <v-card>
        <DialogHeader
          icon="pin-outline"
          @close="closePinnedMetaDialog"
          :header="t('meta.settings.editing_pinned_meta')"
          closable
        />

        <v-card-text class="py-4 px-2 px-sm-4">
          <SettingsMediaTypeAddedMeta
            v-if="itemsStore.type === 'media' && mediaType"
            :media-type="mediaType"
          />
          <MetaSettingsPinned
            v-if="itemsStore.type === 'tag' && meta"
            :meta="meta"
          />
        </v-card-text>
      </v-card>
    </v-dialog>

    <Teleport to="body">
      <div
        v-if="cardMarqueeActive && cardMarqueeStyle"
        class="card-marquee"
        :style="cardMarqueeStyle"
        aria-hidden="true"
      />
    </Teleport>
  </v-container>
</template>

<script setup lang="ts">
import {ref, computed, watch, onMounted, onBeforeUnmount} from 'vue'
import {getMainScrollEl} from '@/utils/mainScroll'
import {useDisplay} from 'vuetify'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {useI18n} from 'vue-i18n'
import {useItemsStore} from '@/stores/items'
import {useSettingsStore} from '@/stores/settings'
import {useRegistrationStore} from '@/stores/registration'
import {useToolbarStore} from '@/stores/toolbar'
import {useAppStore} from '@/stores/app'
import {useItemsPage} from '@/composable/useItemsPage'
import {useItemsPageInit} from '@/composable/useItemsPageInit'
import {useItemsPageEvents} from '@/composable/useItemsPageEvents'
import useVideoImageGenerator from '@/composable/GeneratingThumbsForVideos'
import type {ItemsPageProps, ItemsPageType} from '@/types/itemsPage'
import type {MediaType} from '@/types/media'
import type {Meta} from '@/types/stores'

// Компоненты
import Item from '@/components/items/Item.vue'
import ItemsBrowseSkeleton from '@/components/items/ItemsBrowseSkeleton.vue'
import ItemsMasonryGrid from '@/components/items/ItemsMasonryGrid.vue'
import ItemsVirtualGrid from '@/components/items/ItemsVirtualGrid.vue'
import {getLayoutMetrics, hasFixedGridRows, getInitialGridRenderCount, isVirtualGridWanted, getMediaCardAspect} from '@/utils/gridLayout'
import {useInfiniteWindowSeek} from '@/composable/useInfiniteWindowSeek'
import {useLibraryReveal} from '@/composable/useLibraryReveal'
import {libraryRevealReturn} from '@/utils/libraryReveal'
import Filters from '@/components/app/Filters.vue'
import AnimatedNumber from '@/components/elements/AnimatedNumber.vue'
import FiltersChips from '@/components/elements/FiltersChips.vue'
import SavedFilters from '@/components/elements/FiltersSaved.vue'
import {emptyQuickFilter, quickFilterCount} from '@/utils/quickFilters'
import {consumePendingSavedQuickRestore} from '@/utils/savedQuickFilters'
import ItemsPaginationBar from '@/components/elements/ItemsPaginationBar.vue'
import QuickActionButton from '@/components/app/QuickActionButton.vue'
import ToolbarSort from '@/components/app/toolbar/ToolbarSort.vue'
import ToolbarGroupBy from '@/components/app/toolbar/ToolbarGroupBy.vue'
import ToolbarAppearance from "@/components/app/toolbar/ToolbarAppearance.vue";
import DialogMediaAdding from '@/components/dialogs/DialogMediaAdding.vue'
import TagsAdd from '@/components/app/appbar/elements/TagsAdd.vue'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import SettingsMediaTypeAddedMeta from '@/components/settings/SettingsMediaTypeAddedMeta.vue'
import MetaSettingsPinned from '@/components/dialogs/meta/MetaSettingsPinned.vue'
import {chooseLibraryFolderAndImport} from '@/composable/useChooseLibraryFolder'
import {ensureSilentStarterMetaForEmptyLibrary} from '@/composable/useEmptyLibraryLanding'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {getCustomImageAspect, isVideoMediaType, isImageMediaType, isComicMediaType} from '@/utils/mediaType'
import {getReadableFileSize} from '@/services/formatUtils'
import {useItemsThumbPrefetch} from '@/composable/useItemsThumbPrefetch'
import {useResponsiveGridLayout} from '@/composable/useResponsiveGridLayout'
import {useItemsFiltersController} from '@/composable/itemsFiltersController'
import {useItemsPageCommands} from '@/composable/itemsPageCommands'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import {useProgressiveItems} from '@/composable/useProgressiveItems'
import RetainedItem from '@/components/items/RetainedItem.vue'
import {useMainScrollOverflow} from '@/composable/useMainScrollOverflow'
import {remountPageTagLayoutItems} from '@/composable/pageTagLayoutRemount'
import {reloadMetaCatalog} from '@/composable/metaCatalog'
import {isImageOnlyItemsView} from '@/utils/itemsView'
import {useCardMarqueeSelection} from '@/composable/useCardMarqueeSelection'
import {clearVisibleItemIds} from '@/utils/visibleItemsWindow'
import {resetVisibilityObserver} from '@/utils/sharedVisibilityObserver'
import {
  buildItemGroups,
  getGroupKeyAndLabel,
  normalizeItemsGroupBy,
  resolveActiveItemsGroupBy,
  type ItemsGroupSection,
} from '@/utils/itemsGroupBy'
import {getFilterObject} from '@/services/formatUtils'
import {compareTagLetterKeys, getTagLetterKey, TAG_LETTER_OTHER} from '@shared/transliterate'
import {
  approximateTagColor,
  compareTagColorSwatches,
  TAG_COLOR_FILTER_NONE,
} from '@shared/tagColorFilter'
import type { MediaItem } from '@/types/stores'

// Пропсы
const props = defineProps<ItemsPageProps>()

// Сторы Pinia
const itemsStore = useItemsStore()
const settingsStore = useSettingsStore()
const toolbarStore = useToolbarStore()
const registrationStore = useRegistrationStore()
const appStore = useAppStore()
const filtersController = useItemsFiltersController()
const pageCommands = useItemsPageCommands()
const {t, locale} = useI18n()
const choosingLibraryFolder = ref(false)

async function onChooseLibraryFolder() {
  if (choosingLibraryFolder.value) return
  choosingLibraryFolder.value = true
  try {
    await chooseLibraryFolderAndImport()
  } finally {
    choosingLibraryFolder.value = false
  }
}

// Константы из Vuetify
const {xs} = useDisplay()

// Запускает watcher генерации превью в composable
useVideoImageGenerator()

// Реактивные переменные
const mediaType = ref<MediaType | null>(null)
const meta = ref<Meta | null>(null)
const container = ref<HTMLElement | null>(null)
const itemsGridRef = ref<HTMLElement | null>(null)
const dialogEditingPinnedMeta = ref(false)
const letterFilter = ref<string | null>(
  settingsStore.showAlphabetFilter === '1' ? itemsStore.namePrefix : null,
)
if (settingsStore.showAlphabetFilter !== '1' && itemsStore.namePrefix) {
  itemsStore.namePrefix = null
}
const colorFilter = ref<string | null>(
  settingsStore.showColorFilter === '1' ? itemsStore.colorFilter : null,
)
if (settingsStore.showColorFilter !== '1' && itemsStore.colorFilter) {
  itemsStore.colorFilter = null
}

const {
  isFiltersReady,
  updatePageSetting,
  flushPageSettings,
  init: runInit,
  loadSavedFilters,
  getFilters,
  getPinnedMeta,
} = useItemsPageInit({
  props,
  mediaType,
  meta,
})

const {
  total,
  totalInDb,
  pages,
  loader,
  isLoadingMore,
  infiniteLoadPending,
  infiniteWindowStart,
  jumpInfiniteWindow,
  listQuery,
  infiniteScrollExhausted,
  is_infinite_scroll,
  showPagination,
  paginationPage,
  paginationJumpPage,
  infiniteIntersectOptions,
  getItemsFromDb,
  getEntitiesOnPage,
  changePage,
  jumpToPage,
  scrollTop,
  resetMediaListState,
  disposeListFetching,
  bindMediaInfiniteScroll,
  unbindMediaInfiniteScroll,
  maybeLoadMoreIfNearBottom,
  refreshScrollRoot,
  loadNextInfinitePage,
} = useItemsPage({
  props,
  mediaType,
  container,
  updatePageSetting,
  // Natural rows must remain in the document for stable upward scrolling; no estimated head spacer.
  keepFullInfiniteWindow: () => true,
})

const showInfiniteLoader = computed(() => isLoadingMore.value || infiniteLoadPending.value)
/** Refilter/reload while stale cards are still on screen — dim the grid, not only pagination. */
const gridRefetchBusy = computed(() => loader.value.is_busy && !loader.value.quiet && itemsStore.itemsOnPage.length > 0)
const infiniteScrollHasMore = computed(() => (
  is_infinite_scroll.value
  && itemsStore.totalFiltered > 0
  && !infiniteScrollExhausted.value
  && infiniteWindowStart.value + itemsStore.itemsOnPage.length < itemsStore.totalFiltered
))

const infiniteScrollReachedEnd = computed(() => (
  is_infinite_scroll.value
  && itemsStore.totalFiltered > 0
  && (
    infiniteScrollExhausted.value
    || infiniteWindowStart.value + itemsStore.itemsOnPage.length >= itemsStore.totalFiltered
  )
))

/**
 * Automatic virtual scroll is restricted to fixed-height rows. Masonry/squares have
 * their own path and grouped sections stay fully rendered.
 */
const useVirtualGrid = computed(() => (
  isVirtualGridWanted('2', Number(itemsStore.totalFiltered) || 0, {
    fixedRowHeight: hasFixedGridRows({
      imageOnly: isImageOnlyItemsView(itemsStore.view),
      chipsGrid: props.items_type === 'tag' && Number(itemsStore.view) === 2,
    }),
  })
  && pageInitialized.value
  && itemsStore.itemsOnPage.length > 0
  && !isMasonryGrid.value
  && !isSquaresGrid.value
  && !groupedSections.value
))
/** Absolute index of the first loaded card (only infinite scroll shifts it). */
const virtualWindowStart = computed(() => (
  is_infinite_scroll.value ? Math.max(0, infiniteWindowStart.value) : 0
))
/**
 * Scrollbar extent = the whole filtered list (fixed row height makes it exact).
 * Infinite scroll: rows outside the loaded window are placeholders until a
 * seek (useInfiniteWindowSeek) or the end sentinel loads them.
 */
const virtualTotalCount = computed(() => {
  const loadedEnd = virtualWindowStart.value + itemsStore.itemsOnPage.length
  if (!is_infinite_scroll.value) return loadedEnd
  return Math.max(loadedEnd, Number(itemsStore.totalFiltered) || 0)
})

const virtualGridRef = ref<InstanceType<typeof ItemsVirtualGrid> | null>(null)

const init = () => runInit({
  disposeListFetching,
  resetMediaListState,
  getItemsFromDb,
})

const {pageInitialized, itemsRenderKey} = useItemsPageEvents({
  props,
  mediaType,
  meta,
  loader,
  total,
  totalInDb,
  is_infinite_scroll,
  init,
  loadSavedFilters,
  updatePageSetting,
  getFilters,
  getPinnedMeta,
  getItemsFromDb,
  getEntitiesOnPage,
  bindMediaInfiniteScroll,
  unbindMediaInfiniteScroll,
  disposeListFetching,
  maybeLoadMoreIfNearBottom,
  refreshScrollRoot,
  loadNextInfinitePage,
})

const {mainScrollOverflowing} = useMainScrollOverflow({
  watchSources: [
    () => itemsStore.itemsOnPage.length,
    () => pageInitialized.value,
    () => infiniteScrollReachedEnd.value,
  ],
})

watch(
  () => pageInitialized.value && total.value === 0 && total.value === totalInDb.value,
  (isTrulyEmpty) => {
    if (isTrulyEmpty && props.items_type === 'media') {
      void ensureSilentStarterMetaForEmptyLibrary()
    }
  },
  {immediate: true},
)

// Компьютеды
const ITEMS = computed(() => itemsStore)
// Media card layouts and tag pages. Video wide view stays out for now.
const cardMarqueeEnabled = computed(() => {
  const view = Number(ITEMS.value.view)
  const mediaView = view === 1 || view === 3 || view === 4 || view === 5 || view === 6
  const tagView = view === 1 || view === 2 || view === 4 || view === 5
  return (props.items_type === 'media' ? mediaView : props.items_type === 'tag' && tagView)
    && pageInitialized.value
    && ITEMS.value.itemsOnPage.length > 0
    && !gridRefetchBusy.value
})
const {active: cardMarqueeActive, boxStyle: cardMarqueeStyle} = useCardMarqueeSelection({
  root: container,
  enabled: cardMarqueeEnabled,
})
const SETTINGS = computed(() => settingsStore)
const activeFilters = computed(() => {
  if (!ITEMS.value.filters || !Array.isArray(ITEMS.value.filters)) {
    return [];
  }
  return ITEMS.value.filters.filter(i => i && i.active);
});

const filtersPanelOpen = computed(() => Boolean(appStore.filters.visible))
const quickActiveCount = computed(() =>
  (letterFilter.value ? 1 : 0) + (colorFilter.value ? 1 : 0),
)
const quickConditionsCount = computed(() => quickFilterCount(itemsStore.quick, props.items_type, itemsStore.filters, itemsStore.filtersJoin))
const activeFiltersCount = computed(() => activeFilters.value.length + quickActiveCount.value + quickConditionsCount.value)
const showEmptyFilterChips = computed(() =>
  activeFilters.value.length > 0
  || quickConditionsCount.value > 0
  || Boolean(itemsStore.find_duplicates)
  || (Array.isArray(itemsStore.listScopeIds) && itemsStore.listScopeIds.length > 0),
)
const isImageGrid = computed(() =>
  props.items_type === 'media' && mediaType.value?.type === 'image' && ITEMS.value.view == 1
)
const isMasonryGrid = computed(() =>
  props.items_type === 'media' && mediaType.value?.type === 'image' && ITEMS.value.view == 3
)
const isSquaresGrid = computed(() =>
  props.items_type === 'media' && mediaType.value?.type === 'image' && ITEMS.value.view == 6
)
const isWideImage = computed(() =>
  props.items_type === 'media' && isVideoMediaType(mediaType.value) && ITEMS.value.view == 2
)
const isLineGrid = computed(() => isWideImage.value)
const isListGrid = computed(() =>
  (props.items_type === 'media' || props.items_type === 'tag') && ITEMS.value.view == 5
)
const isChipsGrid = computed(() =>
  props.items_type === 'tag' && ITEMS.value.view == 2
)
const tagImageAspectRatio = computed(() => {
  if (props.items_type !== 'tag') return undefined
  const ratio = Number(meta.value?.imageAspectRatio)
  return Number.isFinite(ratio) && ratio > 0 ? ratio : undefined
})
/** Tag meta aspect only on tag pages; media cards estimate as 16:9, except comic covers and custom sections with their own ratio. */
const virtualCardAspectRatio = computed(() => {
  if (tagImageAspectRatio.value) return tagImageAspectRatio.value
  if (props.items_type === 'media') {
    return getCustomImageAspect(mediaType.value) ?? getMediaCardAspect(isComicMediaType(mediaType.value))
  }
  return undefined
})
const listItemType = computed((): ItemsPageType =>
  props.items_type === 'tag' ? 'tag' : 'media',
)

const itemsGridLayoutOptions = computed(() => ({
  size: ITEMS.value.size,
  gapSize: 'auto',
  imageGrid: isImageGrid.value || isMasonryGrid.value || isSquaresGrid.value,
  wideImage: isWideImage.value,
  lineGrid: isLineGrid.value,
  listGrid: isListGrid.value,
  chipsGrid: isChipsGrid.value,
  imageOnly: isImageOnlyItemsView(ITEMS.value.view),
  imageAspectRatio: virtualCardAspectRatio.value,
}))
// A viewport-sized fallback avoids growing the first batch inside the initial ResizeObserver delivery.
const retainDistantCards = computed(() => props.items_type === 'media' && Number(ITEMS.value.view) === 1)
const initialCardCount = ref(getInitialGridRenderCount(window.innerWidth, window.innerHeight, itemsGridLayoutOptions.value))
const {renderedItems, isRendering: isRenderingCards} = useProgressiveItems(
  computed(() => pageInitialized.value ? ITEMS.value.itemsOnPage : []),
  itemsRenderKey,
  computed(() => props.items_type === 'media'),
  3,
  initialCardCount,
)

const progressiveInfiniteIntersectOptions = computed(() => ({
  ...infiniteIntersectOptions.value,
  handler: (visible: boolean) => {
    infiniteIntersectOptions.value.handler(visible && !isRenderingCards.value)
  },
}))
watch(isRenderingCards, (pending) => {
  if (pending) infiniteIntersectOptions.value.handler(false)
}, {immediate: true, flush: 'sync'})

const groupedSections = computed(() => {
  if (isMasonryGrid.value || isSquaresGrid.value) return null
  const groupBy = resolveActiveItemsGroupBy(
    ITEMS.value.groupBy,
    ITEMS.value.sortBy,
    listItemType.value,
  )
  if (groupBy === 'none') return null

  const metaId = Number(ITEMS.value.groupByMetaId)
  const usePinnedMetaId = listItemType.value === 'tag'
  const assigned = ITEMS.value.sortedAssigned.find((row) => {
    const rowMetaId = Number(
      usePinnedMetaId
        ? (row.pinnedMetaId ?? row.meta?.id)
        : (row.metaId ?? row.meta?.id),
    )
    return rowMetaId === metaId
  })
  const tagsById = new Map(appStore.tags.map((tag) => [Number(tag.id), tag.name || '']))
  const options = {
    locale: locale.value,
    t: (key: string, params?: Record<string, string | number>) =>
      params ? t(key, params) : t(key),
    metaId: Number.isFinite(metaId) ? metaId : null,
    metaType: assigned?.meta?.type || null,
    direction: ITEMS.value.sortDir || 'asc',
    resolveTagName: (tagId: number) => tagsById.get(Number(tagId)) || `#${tagId}`,
  }

  const serverGroups = ITEMS.value.groups || []
  if (serverGroups.length) {
    const itemsByKey = new Map<string, MediaItem[]>()
    for (const item of renderedItems.value) {
      const {key} = getGroupKeyAndLabel(item, groupBy, ITEMS.value.sortBy, options)
      const list = itemsByKey.get(key) || []
      list.push(item)
      itemsByKey.set(key, list)
    }

    const sections: ItemsGroupSection<MediaItem>[] = []
    for (const group of serverGroups) {
      const items = itemsByKey.get(group.key)
      if (!items?.length) continue
      const localized = getGroupKeyAndLabel(items[0], groupBy, ITEMS.value.sortBy, options)
      sections.push({
        key: group.key,
        label: localized.label || group.label,
        items,
        count: group.count,
        filter: group.filter ?? localized.filter ?? null,
      })
    }
    if (sections.length) return sections
  }

  // Fallback when server groups are missing or keys don't match page items.
  const fallback = buildItemGroups(
    renderedItems.value,
    groupBy,
    ITEMS.value.sortBy,
    options,
  )
  return fallback.length ? fallback : null
})

const canFilterPinnedMetaGroups = computed(() =>
  resolveActiveItemsGroupBy(
    ITEMS.value.groupBy,
    ITEMS.value.sortBy,
    listItemType.value,
  ) === 'pinnedMeta',
)

const canOpenGroupFilter = (section: ItemsGroupSection<MediaItem>) => {
  if (!canFilterPinnedMetaGroups.value || !section.filter) return false
  if (section.filter.tagIds) return true
  if (section.key === '#') return true
  return section.filter.value != null
}

const openGroupFilter = (section: ItemsGroupSection<MediaItem>) => {
  if (!canOpenGroupFilter(section) || !section.filter) return

  const {metaId, type, tagIds, value} = section.filter
  let filter

  if (type === 'array' || type === 'select' || tagIds) {
    if (section.key === '#' || !tagIds?.length) {
      filter = getFilterObject({
        param: metaId,
        type: 'array',
        cond: 'is null',
        val: null,
      })
    } else {
      filter = getFilterObject({
        param: metaId,
        type: 'array',
        cond: 'in all',
        val: tagIds,
      })
    }
  } else if (section.key === '#' || value == null || value === '') {
    filter = getFilterObject({
      param: metaId,
      type: type || 'string',
      cond: 'is null',
      val: null,
    })
  } else {
    filter = getFilterObject({
      param: metaId,
      type: type || 'string',
      cond: 'like',
      val: String(value),
    })
  }

  itemsStore.updateMultiple({
    filters: [...ITEMS.value.filters, filter],
    groupBy: 'none',
    groupByMetaId: null,
    groups: [],
    page: 1,
  })
  pageCommands.setGroupBy('none')
  // Let Filters.vue sync store → local filters before apply (same pattern as ItemPinnedMeta).
  setTimeout(() => {
    void filtersController.apply()
  }, 0)
}

// Saved-filter chips used to reset the active filters on their own unmount.
// They now live inside the filters panel (mounted only while it is open and
// the chips are enabled), so the reset is tied to the page lifecycle instead.
watch(pageInitialized, (ready, wasReady) => {
  if (wasReady && !ready) itemsStore.clearSavedFilters()
})

onBeforeUnmount(() => {
  itemsStore.clearSavedFilters()
  clearVisibleItemIds()
  resetVisibilityObserver()
  void flushPageSettings()
})
/* After pageInitialized / groupedSections: the watcher reads useVirtualGrid at setup. */
useInfiniteWindowSeek({
  gridRef: virtualGridRef,
  enabled: () => useVirtualGrid.value && is_infinite_scroll.value,
  getWindow: () => ({
    start: virtualWindowStart.value,
    loaded: itemsStore.itemsOnPage.length,
    total: virtualTotalCount.value,
  }),
  isBusy: () => loader.value.is_busy || isLoadingMore.value,
  jump: jumpInfiniteWindow,
})

const {restorePrevious: restoreLibraryRevealFilters} = useLibraryReveal({
  props,
  pageInitialized,
  isInfinite: is_infinite_scroll,
  jumpInfiniteWindow,
  changePage,
  listQuery,
})

const itemsGridClasses = computed(() => [
  `item__size-${[1, 3, 4, 6].includes(Number(ITEMS.value.view)) ? 3 : Math.round(ITEMS.value.size)}`,
  'gap-size-xs',
  {'card-grid': ITEMS.value.view == 1 || ITEMS.value.view == 4},
  {'chips-grid': isChipsGrid.value},
  {'line-grid': isLineGrid.value},
  {'wide-image': isWideImage.value},
  {'image-grid': isImageGrid.value},
  {'masonry-grid': isMasonryGrid.value},
  {'list-grid': isListGrid.value},
])
const {
  gridStyle: itemsGridStyle,
  settledContainerWidth: settledGridWidth,
} = useResponsiveGridLayout(
  itemsGridRef,
  itemsGridLayoutOptions,
)
// Remount retained shells only when columns change after width settles — not on every
// stretch pixel (that re-rendered every card and made them flicker while resizing).
const retainedLayoutKey = computed(() => {
  if (settledGridWidth.value <= 0) return 0
  return getLayoutMetrics(settledGridWidth.value, itemsGridLayoutOptions.value).columnCount
})
// ResizeObserver supplies width; read the viewport only on resize, never on scroll frames.
const renderViewportHeight = ref(window.innerHeight)
const updateRenderViewport = () => {
  renderViewportHeight.value = (getMainScrollEl() as HTMLElement | null)?.clientHeight || window.innerHeight
}
onMounted(() => {
  updateRenderViewport()
  window.addEventListener('resize', updateRenderViewport, {passive: true})
})
onBeforeUnmount(() => window.removeEventListener('resize', updateRenderViewport))
watch([settledGridWidth, renderViewportHeight, itemsGridLayoutOptions], () => {
  if (settledGridWidth.value > 0) initialCardCount.value = getInitialGridRenderCount(settledGridWidth.value, renderViewportHeight.value, itemsGridLayoutOptions.value)
}, {immediate: true, flush: 'sync'})

const reg = computed(() => registrationStore.reg)

// Real first letters of this category's tags (Latin diacritics merged, `#` for digits, symbols and other scripts).
const alphabetLetters = computed(() => {
  const metaId = Number(props.metaId)
  if (!Number.isFinite(metaId) || metaId <= 0) return [] as string[]
  const letters = new Set<string>()
  for (const tag of appStore.tags) {
    if (Number(tag.metaId) !== metaId) continue
    letters.add(getTagLetterKey(String(tag.name ?? '')))
  }
  return [...letters].sort(compareTagLetterKeys)
})

// A long strip folds to a few rows; `#` always stays visible.
const ALPHABET_FOLDED_LIMIT = 27
const alphabetExpanded = ref(false)
const alphabetHiddenCount = computed(() => {
  const all = alphabetLetters.value
  return all.length > ALPHABET_FOLDED_LIMIT + 3 ? all.length - ALPHABET_FOLDED_LIMIT : 0
})
const visibleAlphabetLetters = computed(() => {
  const all = alphabetLetters.value
  if (!alphabetHiddenCount.value || alphabetExpanded.value) return all
  const head = all.filter((letter) => letter !== TAG_LETTER_OTHER).slice(0, ALPHABET_FOLDED_LIMIT)
  if (letterFilter.value && !head.includes(letterFilter.value) && all.includes(letterFilter.value)) {
    head.push(letterFilter.value)
  }
  return all.includes(TAG_LETTER_OTHER) && !head.includes(TAG_LETTER_OTHER)
    ? [...head, TAG_LETTER_OTHER]
    : head
})

function toggleLetterFilter(letter: string): void {
  if (letterFilter.value === letter) {
    letterFilter.value = null
  } else {
    letterFilter.value = letter
  }
}

watch(letterFilter, (val) => {
  if (itemsStore.type !== 'tag') return
  itemsStore.updateState({key: 'page', value: 1})
  itemsStore.namePrefix = val
  void getItemsFromDb()
})

watch(() => settingsStore.showAlphabetFilter, (val) => {
  if (val === '1') return
  if (letterFilter.value) {
    letterFilter.value = null
    return
  }
  if (!itemsStore.namePrefix) return
  itemsStore.namePrefix = null
  if (itemsStore.type === 'tag') {
    itemsStore.updateState({key: 'page', value: 1})
    void getItemsFromDb()
  }
})

const categoryTagColors = computed(() => {
  const metaId = Number(props.metaId)
  if (!Number.isFinite(metaId) || metaId <= 0) return [] as string[]
  const unique = new Set<string>()
  for (const tag of appStore.tags) {
    if (Number(tag.metaId) !== metaId) continue
    const bucket = approximateTagColor(tag.color)
    if (!bucket) continue
    unique.add(bucket)
  }
  return [...unique].sort(compareTagColorSwatches)
})

const showColorFilterBar = computed(() => (
  props.items_type === 'tag'
  && settingsStore.showColorFilter === '1'
  && !!meta.value?.color
))

const showAlphabetBar = computed(() => (
  props.items_type === 'tag'
  && settingsStore.showAlphabetFilter === '1'
  && alphabetLetters.value.length > 0
))

const quickToggles = computed(() => {
  const toggles: Array<{option: 'showAlphabetFilter' | 'showColorFilter' | 'showSavedFilters', title: string}> = []
  if (props.items_type === 'tag') {
    toggles.push({option: 'showAlphabetFilter', title: t('settings_labels.appearance.alphabet_filter')})
    if (meta.value?.color) {
      toggles.push({option: 'showColorFilter', title: t('settings_labels.appearance.color_filter')})
    }
  }
  toggles.push({option: 'showSavedFilters', title: t('settings_labels.appearance.saved_filters')})
  return toggles
})

const deckMoreMenu = computed(() => xs.value)
const deckMoreOpen = ref(false)
const isGrouped = computed(() => normalizeItemsGroupBy(itemsStore.groupBy) !== 'none')

const showSavedChips = computed(() => (
  settingsStore.showSavedFilters === '1' && (itemsStore.filters_saved?.length ?? 0) > 0
))

// "Presets" section of the filters panel can be folded; state is remembered.

const quickAllHidden = computed(() => (
  !showAlphabetBar.value && !showColorFilterBar.value && !showSavedChips.value
))

// Quick filters belong to the page they were set on: start every list with none.
// A saved view applied in the same tick may already have queued its conditions.
itemsStore.quick = consumePendingSavedQuickRestore() ?? emptyQuickFilter()

// Duration only exists for video libraries: drop a leftover range after switching media type.
watch(mediaType, (type) => {
  if (isVideoMediaType(type)) return
  const quick = itemsStore.quick
  if (quick.durationMin == null && quick.durationMax == null) return
  itemsStore.quick = {...quick, durationMin: null, durationMax: null}
  void getItemsFromDb()
})

function toggleColorFilter(value: string): void {
  if (colorFilter.value === value) {
    colorFilter.value = null
  } else {
    colorFilter.value = value
  }
}

function clearColorFilter(): void {
  if (colorFilter.value) {
    colorFilter.value = null
    return
  }
  if (!itemsStore.colorFilter) return
  itemsStore.colorFilter = null
  if (itemsStore.type === 'tag') {
    itemsStore.updateState({key: 'page', value: 1})
    void getItemsFromDb()
  }
}

watch(colorFilter, (val) => {
  if (itemsStore.type !== 'tag') return
  itemsStore.updateState({key: 'page', value: 1})
  itemsStore.colorFilter = val
  void getItemsFromDb()
})

watch(() => settingsStore.showColorFilter, (val) => {
  if (val === '1') return
  clearColorFilter()
})

watch(() => meta.value?.color, (enabled) => {
  if (meta.value == null) return
  if (enabled) return
  clearColorFilter()
})

useItemsThumbPrefetch({
  items: computed(() => ITEMS.value.itemsOnPage),
  itemsType: listItemType,
  mediaType,
  metaId: computed(() => props.metaId),
})

const jumpPageForPagination = computed({
  get: (): number | undefined => paginationJumpPage.value ?? undefined,
  set: (value: number | undefined) => {
    paginationJumpPage.value = value ?? null
  },
})

const paginationTotalVisible = computed(() =>
  xs.value ? 5 : Number(SETTINGS.value.numberOfPagesLimit) || 7,
)

// The header badge keeps the last settled counts while a list is loading, so it neither
// flickers out nor counts through transient zeros; it animates to the new numbers once loaded.
const shownTotal = ref(total.value)
const shownTotalInDb = ref(totalInDb.value)
watch([() => loader.value.is_busy, total, totalInDb], ([busy]) => {
  if (busy) return
  shownTotal.value = total.value
  shownTotalInDb.value = totalInDb.value
})

const filesizeBytes = computed(() => (props.items_type === 'media' ? ITEMS.value.totalFilesize || 0 : 0))
const shownFilesize = ref(filesizeBytes.value)
watch([() => loader.value.is_busy, filesizeBytes], ([busy]) => {
  if (!busy) shownFilesize.value = filesizeBytes.value
})

const pageTitle = computed(() => {
  if (props.items_type === 'media' && mediaType.value) {
    return getMediaTypeName(mediaType.value, t)
  }
  return ITEMS.value.name
})

const image_filters_no_results = computed(() => {
  let img_path = ''
  if (props.items_type === 'tag') {
    img_path = '/images/filters/filters-no-results-tag.svg';
  } else if (props.items_type === 'media') {
    img_path = '/images/filters/filters-no-results-file.svg';
    if (isVideoMediaType(mediaType.value)) {
      img_path = '/images/filters/filters-no-results-video.svg';
    } else if (isImageMediaType(mediaType.value)) {
      img_path = '/images/filters/filters-no-results-file.svg';
    }
  }
  return img_path;
})

function openFilters() {
  appStore.filters.visible = true
}

function clearAllFilters() {
  filtersController.deactivateAll()
}

// Методы
const toggleCustomization = () => {
  const toolbarStore = useToolbarStore()
  toolbarStore.appearance.show = !toolbarStore.appearance.show
}

const closeDeckPanels = () => {
  appStore.filters.visible = false
  toolbarStore.appearance.show = false
}

const openCustomizationFromMenu = () => {
  deckMoreOpen.value = false
  toggleCustomization()
}

const updatePinnedMeta = () => {
  if (itemsStore.type === 'tag') {
    void reloadMetaCatalog()
  }
  void pageCommands.refreshAssignedMeta()
  remountPageTagLayoutItems()
}

const closePinnedMetaDialog = () => {
  dialogEditingPinnedMeta.value = false
  updatePinnedMeta()
}

defineEmits<{
  addMedia: []
  playVideo: [payload: unknown]
}>()
</script>

<style lang="scss">
/* Paged (non-virtual) grid: no content-visibility — skipped cards used a fixed
   intrinsic-size estimate, so real heights caused layout jumps and thumb flicker
   while scrolling. A page is small enough to render fully. */

.items-group-header {
  flex: 0 0 100%;
  width: 100%;
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 12px 4px 4px;
  margin-top: 8px;
  border-bottom: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  box-sizing: border-box;
}

.items-group-header:first-child {
  margin-top: 0;
  padding-top: 4px;
}

.items-group-header__label {
  font-size: 1.125rem;
  font-weight: 600;
  letter-spacing: 0.02em;
  line-height: 1.2;
}

.items-group-header__count {
  font-size: 0.75rem;
  opacity: 0.6;
}

.items-group-header__action {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 2px 4px;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 0.8125rem;
  line-height: 1.2;
  opacity: 0.7;
  cursor: pointer;
}

.items-group-header__action:hover {
  opacity: 1;
}

.items-group-hint {
  flex: 0 0 100%;
  width: 100%;
  font-size: 0.8125rem;
  opacity: 0.7;
  padding: 0 4px 8px;
}

.infinite-loader-full-height {
  text-align: center;
  padding: 12px 0 24px;
  /* Loader must not steal scroll anchoring from the card grid above. */
  overflow-anchor: none;
}

.infinite-loader-slot {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 40px;
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.15s ease;
}

.infinite-loader-slot--active {
  opacity: 1;
}

.scroll-top-after-items {
  display: flex;
  justify-content: center;
  padding: 60px 0 24px;
}

.infinite-scroll-sentinel {
  width: 100%;
  height: 1px;
  pointer-events: none;
  overflow-anchor: none;
}

/* ── Quick filters (inside the filters panel): shared "track" look ── */
.items-alphabet,
.items-color-filter {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  width: fit-content;
  max-width: 100%;
  padding: 4px;
  border-radius: 14px;
  background: rgba(var(--v-theme-on-surface), 0.04);
  box-shadow: inset 0 0 0 1px rgba(var(--v-theme-on-surface), 0.05);
}

.items-alphabet {
  gap: 2px;
}

.items-alphabet__btn {
  min-width: 30px;
  height: 30px;
  padding: 0 6px;
  border: none;
  border-radius: 10px;
  background: transparent;
  color: rgba(var(--v-theme-on-surface), 0.62);
  font-size: 0.8125rem;
  font-weight: 600;
  letter-spacing: 0.02em;
  line-height: 30px;
  text-align: center;
  cursor: pointer;
  transition: background-color 0.15s ease, color 0.15s ease, box-shadow 0.15s ease;

  &:hover {
    background: rgba(var(--v-theme-primary), 0.1);
    color: rgb(var(--v-theme-primary));
  }

  &:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px rgba(var(--v-theme-primary), 0.5);
  }

  &--active,
  &--active:hover {
    background: rgb(var(--v-theme-primary));
    color: rgb(var(--v-theme-on-primary));
    box-shadow: 0 2px 6px rgba(var(--v-theme-primary), 0.35);
  }
}

.items-color-filter {
  gap: 6px;
  padding: 8px 10px;
  border-radius: 999px;
}

.items-color-filter__swatch {
  position: relative;
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: transparent;
  cursor: pointer;
  flex-shrink: 0;
  /* thin inner edge so light swatches don't melt into the track */
  box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.14);
  transition: box-shadow 0.15s ease, transform 0.15s ease;

  &:hover {
    transform: scale(1.12);
  }

  &:focus-visible {
    outline: none;
    box-shadow:
      inset 0 0 0 1px rgba(0, 0, 0, 0.14),
      0 0 0 2px rgb(var(--v-theme-surface)),
      0 0 0 4px rgba(var(--v-theme-primary), 0.5);
  }

  &--none {
    background: rgb(var(--v-theme-surface));
    box-shadow: inset 0 0 0 1.5px rgba(var(--v-theme-on-surface), 0.28);

    &::after {
      content: '';
      position: absolute;
      left: 22%;
      right: 22%;
      top: calc(50% - 0.75px);
      height: 1.5px;
      border-radius: 1px;
      background: rgba(var(--v-theme-on-surface), 0.5);
      transform: rotate(-45deg);
    }
  }

  &--active,
  &--active:hover {
    transform: scale(1.12);
    box-shadow:
      inset 0 0 0 1px rgba(0, 0, 0, 0.14),
      0 0 0 2px rgb(var(--v-theme-surface)),
      0 0 0 4px rgb(var(--v-theme-primary));
  }
}

/* ── Quick filters strip above the conditions: alphabet / colors, then saved views ── */
.filters-top__quick .items-quick-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}

.filters-top__quick .items-alphabet,
.filters-top__quick .items-color-filter {
  box-sizing: border-box;
  width: 100%;
  border-radius: 14px;
}

.filters-top__quick .items-color-filter {
  gap: 8px;
  padding: 10px 12px;
}

.filters-top__quick .sf-chips.d-flex {
  margin: 0 -4px;
}

/* Active quick filters shown under the deck while the panel is closed */
.items-quick-active {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 20px;
}

.items-quick-active__chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 8px 0 12px;
  border: none;
  border-radius: 999px;
  background: rgba(var(--v-theme-primary), 0.12);
  color: rgb(var(--v-theme-primary));
  font-size: 0.8125rem;
  font-weight: 600;
  cursor: pointer;
  transition: background-color 0.15s ease;

  &:hover {
    background: rgba(var(--v-theme-primary), 0.2);
  }

  &:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px rgba(var(--v-theme-primary), 0.5);
  }
}

.items-quick-active__swatch {
  width: 16px;
  height: 16px;
  pointer-events: none;

  &:hover {
    transform: none;
  }
}

.card-marquee {
  position: fixed;
  z-index: 18;
  pointer-events: none;
  box-sizing: border-box;
  border: 1px solid rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.14);
  border-radius: 2px;
}

body.is-card-marquee,
body.is-card-marquee * {
  cursor: default !important;
  user-select: none !important;
}

.items-layout-container .items-pagination--busy {
  opacity: 0.6;
  transition: opacity 0.15s ease;
}

.items-layout-container .items-page-grid--busy {
  position: relative;
  opacity: 0.55;
  pointer-events: none;
  transition: opacity 0.15s ease;
  filter: saturate(0.85);
}

.items-layout-container .items-page-grid--busy::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background:
    linear-gradient(
      110deg,
      rgba(var(--v-theme-surface), 0) 20%,
      rgba(var(--v-theme-on-surface), 0.06) 45%,
      rgba(var(--v-theme-surface), 0) 70%
    );
  background-size: 200% 100%;
  animation: items-grid-busy-shimmer 1.2s ease-in-out infinite;
  pointer-events: none;
}

@keyframes items-grid-busy-shimmer {
  0% { background-position: 120% 0; }
  100% { background-position: -40% 0; }
}

.items-layout-container .items-pagination--top {
  margin: 16px 0 32px;
}

.items-layout-container .items-pagination--bottom {
  margin: 40px 0 calc(32px + var(--floating-bottom-dock-reserve, 0px));
}

.item[data-library-reveal] {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: 2px;
}
</style>