<template>
  <v-container
    v-if="appStore.localhost && appStore.is_app_ready"
    ref="pageRoot"
    class="folders-page items-layout-container"
  >
    <PageControlDeck
      class="folders-control-deck"
      icon="folder-outline"
      :title="pageTitle"
      :panel-open="showAppearancePanel || showFiltersPanel"
      @close-panels="showAppearancePanel = showFiltersPanel = false"
    >
      <template v-if="!loading && entryCount > 0" #badges>
        <span class="items-page-header__meta">
          {{ entryCount }}
        </span>
      </template>

      <template #controls="{inAppBar, labels, togglePanel, panelActive}">
        <DeckSortPicker
          :compact="inAppBar"
          :labeled="labels"
          v-model="sortParam"
          :items="pickerOptions"
          :direction="sort === 'name-asc' ? 'asc' : 'desc'"
          :has-direction="sortHasDirection"
          @toggle-direction="toggleSortDir"
        />

        <AppBarButton
          v-if="labels"
          :action="() => { showAppearancePanel = togglePanel(showAppearancePanel) }"
          :text="t('appbar.buttons.customize')"
          icon="tune-variant"
          :active="panelActive(showAppearancePanel)"
        />
        <v-btn
          v-else
          :aria-label="t('appbar.buttons.customize')"
          @click="showAppearancePanel = togglePanel(showAppearancePanel)"
          v-tooltip:top="t('appbar.buttons.customize')"
          color="primary"
          :variant="panelActive(showAppearancePanel) ? 'flat' : 'tonal'"
          size="small"
          icon
        >
          <v-icon size="18">mdi-tune-variant</v-icon>
        </v-btn>

        <AppBarButton
          v-if="labels"
          :action="() => { showFiltersPanel = togglePanel(showFiltersPanel) }"
          :text="t('appbar.buttons.filter')"
          icon="filter-outline"
          :badge="activeFiltersCount"
          :active="panelActive(showFiltersPanel)"
        />
        <v-btn
          v-else
          :aria-label="activeFiltersCount ? `${t('appbar.buttons.filter')} (${activeFiltersCount})` : t('appbar.buttons.filter')"
          @click="showFiltersPanel = togglePanel(showFiltersPanel)"
          v-tooltip:top="t('appbar.buttons.filter')"
          color="primary"
          :variant="panelActive(showFiltersPanel) ? 'flat' : 'tonal'"
          size="small"
          icon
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
          <v-icon
            v-else
            size="18"
          >
            mdi-filter-outline
          </v-icon>
        </v-btn>
      </template>



      <div class="folders-page__explorer items-control-deck__fixed-part">
        <div class="folders-page__nav">
          <div class="folders-page__nav-cluster">
            <button
              type="button"
              class="folders-page__nav-btn"
              :disabled="!canGoBack"
              :aria-label="t('folders_browser.back')"
              @click="goHistoryBack"
            >
              <v-icon size="16" icon="mdi-arrow-left"/>
            </button>
            <button
              type="button"
              class="folders-page__nav-btn"
              :disabled="!canGoForward"
              :aria-label="t('folders_browser.forward')"
              @click="goHistoryForward"
            >
              <v-icon size="16" icon="mdi-arrow-right"/>
            </button>
            <button
              type="button"
              class="folders-page__nav-btn"
              :disabled="!canGoUp"
              :aria-label="t('folders_browser.up')"
              @click="goUp"
            >
              <v-icon size="16" icon="mdi-arrow-up"/>
            </button>
            <span
              class="folders-page__nav-divider"
              aria-hidden="true"
            />
            <v-menu
              location="bottom start"
              content-class="folders-page__more-menu folders-page__places-menu"
            >
              <template #activator="{props: menuProps}">
                <button
                  v-bind="menuProps"
                  type="button"
                  class="folders-page__nav-btn"
                  :class="{'folders-page__nav-btn--on': Boolean(activePlaceId)}"
                  :aria-label="t('media.adding.browser_places')"
                  v-tooltip:top="t('media.adding.browser_places')"
                >
                  <v-icon size="16" icon="mdi-dots-horizontal"/>
                </button>
              </template>
              <v-list density="compact">
                <v-list-item
                  prepend-icon="mdi-folder-home-outline"
                  :title="t('folders_browser.roots')"
                  :active="activePlaceId === LIBRARY_PLACE_ID"
                  slim
                  @click="onSelectPlace(null)"
                />
                <template v-if="places.length">
                  <v-divider class="my-1"/>
                  <v-list-item
                    v-for="place in places"
                    :key="place.id"
                    :prepend-icon="place.icon || 'mdi-folder'"
                    :title="placeLabel(place)"
                    :active="activePlaceId === place.id"
                    slim
                    @click="onSelectPlace(place.path)"
                  />
                </template>
                <template v-if="remotePlaces.length">
                  <v-divider class="my-1"/>
                  <v-list-subheader>{{ t('folders_browser.network_connections') }}</v-list-subheader>
                  <v-list-item
                    v-for="place in remotePlaces"
                    :key="place.id"
                    :prepend-icon="place.icon"
                    :title="place.name"
                    :active="activePlaceId === place.id"
                    slim
                    @click="onSelectPlace(place.path)"
                  />
                </template>
              </v-list>
            </v-menu>
          </div>

          <nav
            class="folders-page__path"
            :aria-label="t('navigation.folders')"
          >
            <template
              v-for="(segment, segIndex) in collapsedCrumbs"
              :key="segment.kind === 'crumb' ? segment.crumb.path : `ellipsis-${segIndex}`"
            >
              <v-icon
                v-if="segIndex > 0"
                icon="mdi-chevron-right"
                size="14"
                class="folders-page__path-sep"
              />
              <v-menu
                v-if="segment.kind === 'ellipsis'"
                location="bottom"
              >
                <template #activator="{props: menuProps}">
                  <button
                    type="button"
                    class="folders-page__path-seg folders-page__path-seg--ellipsis"
                    :disabled="loading"
                    :aria-label="t('navigation.more')"
                    v-bind="menuProps"
                  >
                    …
                  </button>
                </template>
                <v-list density="compact" min-width="160">
                  <v-list-item
                    v-for="hidden in segment.hidden"
                    :key="hidden.path"
                    :title="hidden.name"
                    :subtitle="formatDisplayPath(hidden.path)"
                    :disabled="loading"
                    @click="navigateTo(hidden.path)"
                  />
                </v-list>
              </v-menu>
              <button
                v-else
                type="button"
                class="folders-page__path-seg"
                :class="{'folders-page__path-seg--current': segment.crumb.path === shownCurrentPath}"
                :disabled="loading"
                :title="formatDisplayPath(segment.crumb.path)"
                @click="navigateTo(segment.crumb.path)"
              >
                {{ segment.crumb.name }}
              </button>
            </template>
          </nav>

          <div
            v-if="currentPath && currentFolderTags.length"
            class="folders-page__current-tags"
          >
            <span
              v-for="chip in currentFolderTags"
              :key="chip.tagId"
              class="folders-page__tag-pill"
              :style="chip.color ? {background: chip.color} : undefined"
            >
              {{ chip.name }}
            </span>
          </div>
          <div class="folders-page__actions">
            <template v-if="currentPath && !isRemoteBrowse">
              <v-btn
                size="small"
                variant="flat"
                color="success"
                rounded="xl"
                :icon="mdAndDown"
                :disabled="loading || !addablePendingCount"
                v-tooltip:top="addablePendingCount
                  ? t('folders_browser.add_to_library')
                  : t('folders_browser.no_addable_files')"
                :aria-label="mdAndDown ? t('folders_browser.add_to_library') : undefined"
                @click="addCurrentFolder"
              >
                <v-icon
                  size="18"
                  :start="!mdAndDown"
                  icon="mdi-plus"
                />
                <span v-if="!mdAndDown">{{ t('folders_browser.add_new') }}</span>
                <span
                  v-if="!mdAndDown && addablePendingCount"
                  class="folders-page__cta-count"
                >
                  {{ addablePendingCount }}
                </span>
              </v-btn>
              <v-btn
                v-if="fsRootPath"
                :aria-label="t('folders_browser.new_folder')"
                size="small"
                variant="tonal"
                rounded="xl"
                icon
                :disabled="loading"
                v-tooltip:top="t('folders_browser.new_folder')"
                @click="openCreateFolderDialog"
              >
                <v-icon size="18" icon="mdi-folder-plus-outline"/>
              </v-btn>
              <v-btn
                v-if="fsRootPath"
                :aria-label="t('folders_browser.new_file')"
                size="small"
                variant="tonal"
                rounded="xl"
                icon
                :disabled="loading"
                v-tooltip:top="t('folders_browser.new_file')"
                @click="openCreateFileDialog"
              >
                <v-icon size="18" icon="mdi-file-plus-outline"/>
              </v-btn>
              <FolderTagsMenu
                :folder-path="currentPath"
                v-model:open="currentTagsMenuOpen"
                @saved="reloadFolderTags"
              >
                <template #activator="{props: menuProps}">
                  <v-btn
                    :aria-label="t('media.adding.folder_tags_edit')"
                    v-bind="menuProps"
                    size="small"
                    variant="tonal"
                    color="primary"
                    rounded="xl"
                    icon
                    v-tooltip:top="t('media.adding.folder_tags_edit')"
                  >
                    <v-icon size="18" icon="mdi-tag-multiple-outline"/>
                  </v-btn>
                </template>
              </FolderTagsMenu>
              <v-btn
                v-if="fsRootPath"
                :aria-label="t('folders_browser.reveal')"
                size="small"
                variant="tonal"
                color="primary"
                rounded="xl"
                icon
                v-tooltip:top="t('folders_browser.reveal')"
                @click="revealPath(currentPath)"
              >
                <v-icon size="18" icon="mdi-folder-open-outline"/>
              </v-btn>
              <v-btn
                :aria-label="t('folders_browser.play_all')"
                size="small"
                variant="tonal"
                color="primary"
                rounded="xl"
                icon
                :disabled="!visibleMedia.length"
                v-tooltip:top="t('folders_browser.play_all')"
                @click="playAllInPath(currentPath)"
              >
                <v-icon size="18" icon="mdi-play"/>
              </v-btn>
            </template>
            <v-btn
              v-else-if="!currentPath"
              size="small"
              variant="flat"
              color="success"
              rounded="xl"
              :icon="mdAndDown"
              v-tooltip:top="mdAndDown ? t('commandPalette.actions.add_media') : undefined"
              :aria-label="mdAndDown ? t('commandPalette.actions.add_media') : undefined"
              @click="openAddMedia"
            >
              <v-icon
                size="18"
                :start="!mdAndDown"
                icon="mdi-plus"
              />
              <span v-if="!mdAndDown">{{ t('commandPalette.actions.add_media') }}</span>
            </v-btn>
            <v-menu
              location="bottom end"
              content-class="folders-page__more-menu"
            >
              <template #activator="{props: menuProps}">
                <v-btn
                  :aria-label="t('common.more')"
                  v-bind="menuProps"
                  size="small"
                  :variant="showHidden ? 'tonal' : 'text'"
                  :color="showHidden ? 'primary' : undefined"
                  rounded="xl"
                  icon
                  v-tooltip:top="t('common.more')"
                >
                  <v-icon size="18" icon="mdi-dots-horizontal"/>
                </v-btn>
              </template>
              <v-list
                density="compact"
                class="folders-page__more-list"
              >
                <v-list-item
                  v-if="currentPath"
                  :prepend-icon="showHidden ? 'mdi-eye-off-outline' : 'mdi-eye-outline'"
                  :title="t('folders_browser.show_hidden')"
                  :active="showHidden"
                  slim
                  @click="showHidden = !showHidden"
                />
                <v-list-item
                  prepend-icon="mdi-folder-multiple-outline"
                  :title="t('media.adding.folder_tags_manager_open')"
                  slim
                  @click="folderTagsManagerOpen = true"
                />
              </v-list>
            </v-menu>
          </div>
        </div>
      </div>

        <div
          v-if="showAppearancePanel"
          class="items-control-deck__appearance items-control-deck__section folders-page__appearance-section"
        >
          <div class="items-control-deck__appearance-close">
            <v-btn
              @click="showAppearancePanel = false"
              size="x-small"
              icon
              variant="text"
              color="primary"
              :aria-label="t('common.close')"
            >
              <v-icon size="16">mdi-close</v-icon>
            </v-btn>
          </div>
          <div class="folders-page__appearance-deck">
            <div class="toolbar-appearance__deck-group">
              <span class="toolbar-appearance__deck-label">{{ t('settings_labels.appearance.item_size') }}</span>
              <PillSlider
                :model-value="itemsStore.size"
                :min="1"
                :max="6"
                :step="foldersViewMode === 'cards' ? 0.01 : 1"
                :aria-label="t('settings_labels.appearance.item_size')"
                class="folders-page__size-slider"
                @update:model-value="itemsStore.size = $event"
              />
            </div>

            <div class="toolbar-appearance__deck-group">
              <span class="toolbar-appearance__deck-label">{{ t('items.view_type') }}</span>
              <div
                class="items-view-track"
                :class="{'items-view-track--icons': mdAndDown}"
              >
                <button
                  type="button"
                  class="items-view-opt"
                  :class="{'items-view-opt--active': foldersViewMode === 'cards'}"
                  :aria-label="t('folders_browser.view_cards')"
                  v-tooltip:top="mdAndDown ? t('folders_browser.view_cards') : undefined"
                  @click="foldersViewMode = 'cards'"
                >
                  <v-icon size="15">mdi-view-module</v-icon>
                  <span v-if="!mdAndDown">{{ t('folders_browser.view_cards') }}</span>
                </button>
                <button
                  type="button"
                  class="items-view-opt"
                  :class="{'items-view-opt--active': foldersViewMode === 'icons'}"
                  :aria-label="t('folders_browser.view_icons')"
                  v-tooltip:top="mdAndDown ? t('folders_browser.view_icons') : undefined"
                  @click="foldersViewMode = 'icons'"
                >
                  <v-icon size="15">mdi-view-grid-outline</v-icon>
                  <span v-if="!mdAndDown">{{ t('folders_browser.view_icons') }}</span>
                </button>
                <button
                  type="button"
                  class="items-view-opt"
                  :class="{'items-view-opt--active': foldersViewMode === 'list'}"
                  :aria-label="t('folders_browser.view_list')"
                  v-tooltip:top="mdAndDown ? t('folders_browser.view_list') : undefined"
                  @click="foldersViewMode = 'list'"
                >
                  <v-icon size="15">mdi-view-list</v-icon>
                  <span v-if="!mdAndDown">{{ t('folders_browser.view_list') }}</span>
                </button>
              </div>
            </div>
          </div>
        </div>

        <div
          v-if="showFiltersPanel"
          class="folders-page__toolbar"
        >
          <div
            class="folders-page__mode-track"
            v-tooltip:top="t('folders_browser.presence_tooltip')"
          >
            <button
              v-for="option in presenceOptions"
              :key="option.value"
              type="button"
              class="folders-page__mode-opt"
              :class="{'folders-page__mode-opt--active': presenceFilter === option.value}"
              @click="presenceFilter = option.value"
            >
              <v-icon
                size="14"
                :icon="option.icon"
              />
              <span>{{ option.title }}</span>
              <span
                v-if="option.value === 'new' && addablePendingCount > 0"
                class="folders-page__mode-badge"
              >
                {{ addablePendingCount }}
              </span>
            </button>
          </div>
          <v-text-field
            ref="searchFieldRef"
            :model-value="searchQuery"
            density="compact"
            variant="outlined"
            hide-details
            clearable
            rounded="xl"
            prepend-inner-icon="mdi-magnify"
            :placeholder="t('folders_browser.search_placeholder')"
            class="folders-page__search"
            @update:model-value="onFolderSearchInput"
            @keydown="onFolderSearchKeydown"
            @keydown.esc.stop="searchQuery = ''"
          />

          <div class="folders-page__filters">
            <div class="folders-page__chip-rail">
              <button
                type="button"
                class="folders-page__filter-chip"
                :class="{'folders-page__filter-chip--on': mediaTypeId == null}"
                @click="setMediaTypeFilter(null)"
              >
                {{ t('folders_browser.all_types') }}
              </button>
              <button
                v-for="mediaType in visibleMediaTypes"
                :key="mediaType.id"
                type="button"
                class="folders-page__filter-chip"
                :class="{'folders-page__filter-chip--on': mediaTypeId === mediaType.id}"
                @click="setMediaTypeFilter(mediaType.id)"
              >
                <v-icon
                  size="13"
                  :icon="`mdi-${mediaType.icon || 'file'}`"
                />
                <span>{{ mediaTypeTitle(mediaType) }}</span>
              </button>
            </div>

            <div
              v-if="uniqueFolderTagChips.length"
              class="folders-page__chip-rail folders-page__chip-rail--tags"
            >
              <button
                type="button"
                class="folders-page__filter-chip folders-page__filter-chip--tag"
                :class="{'folders-page__filter-chip--on': tagFilterId == null}"
                @click="tagFilterId = null"
              >
                <v-icon size="13" icon="mdi-tag-multiple-outline"/>
                <span>{{ t('folders_browser.all_tags') }}</span>
              </button>
              <button
                v-for="chip in uniqueFolderTagChips"
                :key="chip.tagId"
                type="button"
                class="folders-page__filter-chip folders-page__filter-chip--tag"
                :class="{'folders-page__filter-chip--on': tagFilterId === chip.tagId}"
                :style="chip.color && tagFilterId === chip.tagId
                  ? {'--chip-accent': chip.color}
                  : undefined"
                @click="tagFilterId = tagFilterId === chip.tagId ? null : chip.tagId"
              >
                {{ chip.name }}
              </button>
            </div>
          </div>

        </div>

      <v-progress-linear
        v-if="loading"
        indeterminate
        color="primary"
        height="2"
        class="folders-page__progress"
      />

      <v-alert
        v-if="fsError"
        type="error"
        variant="tonal"
        density="compact"
        rounded="lg"
        class="ma-2 text-caption"
      >
        {{ fsError }}
        <div
          v-if="isRemoteBrowse"
          class="folders-page__error-actions"
        >
          <v-btn
            v-for="place in remotePlaces"
            :key="place.id"
            size="x-small"
            variant="tonal"
            :prepend-icon="place.icon"
            :disabled="loading"
            @click="onSelectPlace(place.path)"
          >
            {{ place.name }}
          </v-btn>
          <v-btn
            size="x-small"
            variant="outlined"
            prepend-icon="mdi-lan-connect"
            @click="router.push({path: '/settings', query: {tab: 'connections'}})"
          >
            {{ t('folders_browser.manage_connections') }}
          </v-btn>
        </div>
      </v-alert>

      <v-alert
        v-if="fsTruncated"
        type="warning"
        variant="tonal"
        density="compact"
        rounded="lg"
        class="ma-2 text-caption"
      >
        {{ t('folders_browser.browser_truncated', {limit: 2000}) }}
      </v-alert>
    </PageControlDeck>

    <div
      v-if="loading"
      class="items-page-grid items-virtual-grid folders-page__skeleton"
    >
      <FoldersBrowseSkeleton
        :size="itemsStore.size"
        gap-size="auto"
        :view-mode="foldersViewMode"
      />
    </div>

    <div
      v-else-if="!visibleFolders.length && !visibleMedia.length && !fsFiles.length && !missingMedia.length && !searchQuery && tagFilterId == null"
      class="folders-page__empty"
    >
      <v-img
        src="/images/no-data.svg"
        width="200"
        aspect-ratio="1.55"
        class="folders-page__empty-art"
        alt=""
        aria-hidden="true"
      />
      <p class="folders-page__empty-copy">
        {{ presenceFilter === 'new'
          ? t('folders_browser.empty_new')
          : currentPath ? t('folders_browser.empty_folder') : t('folders_browser.empty_library') }}
      </p>
      <v-btn
        v-if="!currentPath"
        color="success"
        variant="flat"
        rounded="xl"
        prepend-icon="mdi-plus"
        @click="openAddMedia"
      >
        {{ t('commandPalette.actions.add_media') }}
      </v-btn>
      <v-btn
        v-else-if="currentPath"
        color="primary"
        variant="tonal"
        rounded="xl"
        prepend-icon="mdi-folder-plus-outline"
        @click="openCreateFolderDialog"
      >
        {{ t('folders_browser.new_folder') }}
      </v-btn>
    </div>

    <div
      v-else-if="!visibleFolders.length && !visibleMedia.length && !fsFiles.length && !missingMedia.length && (searchQuery || tagFilterId != null)"
      class="folders-page__empty"
    >
      <div
        class="folders-page__empty-orb"
        aria-hidden="true"
      >
        <span class="folders-page__empty-glow"/>
        <v-icon
          size="44"
          icon="mdi-magnify"
        />
      </div>
      <p class="folders-page__empty-copy">
        {{ t('folders_browser.search_empty') }}
      </p>
    </div>

    <div
      v-else-if="visibleFolders.length || visibleMedia.length || fsFiles.length || missingMedia.length"
      class="items-page-grid items-virtual-grid"
    >
      <FoldersVirtualGrid
        :folders="visibleFolders"
        :media="visibleMedia"
        :fs-files="fsFiles"
        :missing-media="missingMedia"
        browse-mode="unified"
        :size="itemsStore.size"
        gap-size="auto"
        :view-mode="foldersViewMode"
        :folder-tags="folderTagsByPath"
        :cover-url-by-media-id="coverUrlByMediaId"
        :reg="registrationStore.reg"
        :select-mode="itemsStore.isSelect"
        :selected-folder-paths="fsSelectionSelectedFolderPaths"
        :selected-fs-file-paths="fsSelectionSelectedFsFilePaths"
        :ingesting-paths="ingestingPaths"
        @open-folder="navigateTo($event)"
        @folder-contextmenu="onFolderContextMenu"
        @media-contextmenu="onMediaContextMenu"
        @fsfile-contextmenu="onFsFileContextMenu"
        @toggle-folder-select="onToggleFolderSelect"
        @toggle-fsfile-select="onToggleFsFileSelect"
        @add-fsfile="onAddPendingFile"
        @focus-fsfile="onFocusPendingFile"
        @tag-drop="onPendingTagDrop"
      />
    </div>

    <FolderTagsMenu
      v-if="contextTagsPath"
      :folder-path="contextTagsPath"
      v-model:open="contextTagsMenuOpen"
      @saved="reloadFolderTags"
    >
      <template #activator="{props: menuProps}">
        <button
          v-bind="menuProps"
          ref="contextTagsActivator"
          class="folders-page__hidden-activator"
          type="button"
          tabindex="-1"
          aria-hidden="true"
        />
      </template>
    </FolderTagsMenu>

    <DialogFolderTagsManager v-model="folderTagsManagerOpen"/>

    <DialogBrowseFolder
      v-model="folderPickerOpen"
      :header="folderPickerOperation === 'copy'
        ? t('folders_browser.copy_selected')
        : t('folders_browser.move_selected')"
      :confirm-text="folderPickerOperation === 'copy'
        ? t('folders_browser.copy_selected')
        : t('folders_browser.move_selected')"
      @confirm="onFolderPickerConfirm"
    />

    <v-dialog
      v-model="createFolderOpen"
      width="420"
      @after-enter="focusCreateFolderInput"
    >
      <v-card rounded="xl">
        <DialogHeader
          :icon="nameDialogIcon"
          :header="nameDialogTitle"
          :close-disabled="createFolderBusy"
          closable
          @close="createFolderOpen = false"
        />
        <v-card-text class="px-5 pb-2">
          <v-text-field
            ref="createFolderInputRef"
            v-model="createFolderName"
            density="compact"
            variant="outlined"
            hide-details="auto"
            rounded="lg"
            autofocus
            class="folders-page__name-dialog"
            :label="nameDialogLabel"
            :disabled="createFolderBusy"
            :error-messages="createFolderError ? [createFolderError] : []"
            @keydown.enter.prevent="submitCreateFolder"
          />
        </v-card-text>
        <v-card-actions class="px-5 pb-5">
          <v-spacer/>
          <v-btn
            variant="text"
            rounded="pill"
            :disabled="createFolderBusy"
            @click="createFolderOpen = false"
          >
            {{ t('common.cancel') }}
          </v-btn>
          <v-btn
            color="primary"
            variant="flat"
            rounded="pill"
            :loading="createFolderBusy"
            :disabled="!createFolderName.trim()"
            @click="submitCreateFolder"
          >
            {{ nameDialogMode === 'rename' ? t('folders_browser.rename_entry') : t('common.create') }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>

    <!-- Clipboard / Selection buffer — shares the bottom dock with the tag tray -->
    <Teleport
      defer
      :to="dockHost"
    >
      <div
        v-if="clipboardTotalCount > 0"
        class="floating-bottom-dock-lane folders-page__clipboard-bar"
        data-dock-order="clipboard"
      >
        <div class="floating-bottom-dock-lane__row">
          <div class="floating-bottom-dock-lane__left">
            <span
              class="floating-bottom-dock-lane__glyph"
              aria-hidden="true"
            >
              <v-icon size="16" icon="mdi-checkbox-multiple-marked-outline"/>
            </span>
            <span class="floating-bottom-dock-lane__title">{{ t('folders_browser.clipboard_title') }}</span>
            <v-chip
              size="x-small"
              color="primary"
              variant="tonal"
              label
              class="ml-2"
            >
              {{ t('folders_browser.selected_count', {count: clipboardTotalCount}) }}
            </v-chip>
          </div>
          <div ref="clipboardEntriesContainerRef" class="floating-bottom-dock-lane__entries">
            <span
              v-if="!clipboardTotalCount"
              class="floating-bottom-dock-lane__empty"
            >
              {{ t('folders_browser.clipboard_empty') }}
            </span>
            <template v-else>
              <v-chip
                v-for="entry in clipboardRenderedChips"
                :key="entry.key"
                size="x-small"
                variant="tonal"
                label
                class="folders-page__clipboard-entry"
                :prepend-icon="entry.icon"
                :title="entry.name"
              >
                <span class="folders-page__clipboard-entry-name">{{ entry.name }}</span>
              </v-chip>
              <v-chip
                size="x-small"
                variant="tonal"
                label
                class="folders-page__clipboard-entry folders-page__clipboard-entry--more"
                :class="{'folders-page__clipboard-entry--more-hidden': clipboardMoreCount <= 0}"
              >
                +{{ clipboardMoreCount || '0' }}
              </v-chip>
            </template>
          </div>
          <div class="floating-bottom-dock-lane__actions">
            <v-btn
              :aria-label="t('folders_browser.copy_names')"
              size="x-small"
              variant="tonal"
              icon="mdi-content-copy"
              v-tooltip:top="t('folders_browser.copy_names')"
              @click="onCopyNames"
            />
            <v-btn
              :aria-label="t('folders_browser.add_selected')"
              size="x-small"
              variant="tonal"
              icon="mdi-plus"
              color="success"
              v-tooltip:top="t('folders_browser.add_selected')"
              :disabled="!selectedAddableCount"
              @click="addSelectedToLibrary"
            />
            <v-btn
              :aria-label="t('folders_browser.copy_selected')"
              size="x-small"
              variant="tonal"
              icon="mdi-content-copy"
              v-tooltip:top="t('folders_browser.copy_selected')"
              :disabled="!fsSelection.selectedCount"
              @click="onCopySelectedTo"
            />
            <v-btn
              :aria-label="t('folders_browser.move_selected')"
              size="x-small"
              variant="tonal"
              icon="mdi-file-move-outline"
              v-tooltip:top="t('folders_browser.move_selected')"
              :disabled="!fsSelection.selectedCount"
              @click="onMoveSelectedTo"
            />
            <div class="floating-bottom-dock-lane__divider"/>
            <v-btn
              :aria-label="t('folders_browser.delete_selected')"
              size="x-small"
              variant="tonal"
              color="error"
              icon="mdi-delete-outline"
              v-tooltip:top="t('folders_browser.delete_selected')"
              @click="onDeleteSelected"
            />
            <v-btn
              :aria-label="t('folders_browser.clipboard_clear')"
              size="x-small"
              variant="tonal"
              icon="mdi-close"
              v-tooltip:top="t('folders_browser.clipboard_clear')"
              @click="clearClipboardSelection"
            />
          </div>
        </div>

        <div
          v-if="fsQueue.totalPending > 0"
          class="folders-page__queue-bar"
        >
          <v-icon size="14" icon="mdi-progress-clock" class="mr-1"/>
          <span class="folders-page__queue-text">
            <template v-if="fsQueue.activeEntry">
              {{ fsQueue.activeEntry.label }}…
            </template>
            <template v-if="fsQueue.pendingCount > 0">
              {{ fsQueue.activeEntry ? ' +' : '' }}{{ fsQueue.pendingCount }} queued
            </template>
          </span>
        </div>
      </div>
    </Teleport>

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
import {formatDisplayPath} from '@/utils/displayPath'
import {confirmLeave} from '@/utils/leaveCheck'
import {escapeHtml} from '@/utils/sanitizeHtml'
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {useRoute, useRouter} from 'vue-router'
import {useDisplay} from 'vuetify'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import DialogHeader from '@/components/elements/DialogHeader.vue'
import DeckSortPicker from '@/components/elements/DeckSortPicker.vue'
import {pickerOption} from '@/utils/pagePickerField'
import PillSlider from '@/components/ui/PillSlider.vue'
import FoldersBrowseSkeleton from '@/components/folders/FoldersBrowseSkeleton.vue'
import FoldersVirtualGrid from '@/components/folders/FoldersVirtualGrid.vue'
import FolderTagsMenu from '@/components/dialogs/FolderTagsMenu.vue'
import DialogFolderTagsManager from '@/components/dialogs/DialogFolderTagsManager.vue'
import DialogBrowseFolder from '@/components/dialogs/DialogBrowseFolder.vue'
import {useAppStore} from '@/stores/app'
import {useItemsStore} from '@/stores/items'
import {useRegistrationStore} from '@/stores/registration'
import {useContextMenu} from '@/stores/contextMenu'
import {anchorRectFromEvent} from '@/components/app/contextMenuDetail'
import {useDialogsStore} from '@/stores/dialogs'
import PageControlDeck from '@/components/elements/PageControlDeck.vue'
import {useFoldersBrowserFocus} from '@/composable/useFoldersBrowserFocus'
import {useFsBrowseSelection} from '@/stores/fsBrowseSelection'
import {useFsOperationsQueue} from '@/stores/fsOperationsQueue'
import {useAppShell} from '@/composable/appShell'
import useItemContextMenu from '@/composable/ItemContextMenu'
import {contextMenuRetargetsSelection} from '@/utils/cardClickSelection'
import {useCardMarqueeSelection} from '@/composable/useCardMarqueeSelection'
import {useEventBus} from '@/utils/eventBus'
import {usePlayerStore} from '@/stores/player'
import {isBlockingOverlayOpen, isTypingTarget} from '@/utils/keyboardTarget'
import {typedApi} from '@/services/typedApi'
import {isRemoteFolderPath, listRemoteDirectory, listRemotePlaces, resolveRemoteBreadcrumbs} from '@/services/foldersRemote'
import {remoteSourceErrorMessage} from '@/services/remoteSourceErrors'
import {failedEntriesReason, folderOperationErrorText} from '@/utils/folderOperationError'
import {setNotification} from '@/services/notificationService'
import {runBulkDeleteJob} from '@/services/bulkDeleteJob'
import {openPath} from '@/services/shellService'
import {copyToClipboard} from '@/utils/copyToClipboard'
import {recalcChipBarOverflow} from '@/utils/chipBarOverflow'
import {FLOATING_BOTTOM_DOCK_HOST} from '@/utils/floatingBottomDock'
import {
  canGoFolderHistoryBack,
  canGoFolderHistoryForward,
  canGoFolderUp,
  emptyFolderNavHistory,
  recordFolderNavPath,
  stepFolderNavHistory,
} from '@/utils/folderNavHistory'
import {getMediaTypeName} from '@/utils/mediaTypeI18n'
import {findMediaTypeById, getMediaDeleteAssetFolder, isVideoMediaType, parseMediaTypeExtensions} from '@/utils/mediaType'
import {CARD_THUMB_MAX_EDGE, resolveMediaThumbDisplayUrl} from '@/utils/thumbSource'
import {useItemsThumbPrefetch} from '@/composable/useItemsThumbPrefetch'
import {useMediaTagTransfer} from '@/composable/useMediaTagTransfer'
import {useFilePreview} from '@/composable/useFilePreview'
import {
  canonicalizeFolderTagPath,
  filterAndSortFolderBrowse,
  folderTagLookupPaths,
  type FolderBrowseSort,
} from '@shared/libraryFolderBrowseUi'
import {
  filterUnifiedPendingFiles,
  mergeUnifiedFolderBrowse,
  sortUnifiedPendingFiles,
  type PresenceFilter,
} from '@shared/unifiedFolderBrowse'
import type {MediaType} from '@/types/media'
import type {ContextMenuEntry, MediaItem} from '@/types/stores'
import type {FolderBrowseTagChip, FolderBrowseTileModel} from '@/components/folders/FolderBrowseTile.vue'
import type {BrowsePlace} from '@/services/typedApi/browse'
import type {FsBrowseEntry} from '@/components/folders/FsBrowseEntry'
import type {MediaTagDragPayload} from '@/utils/mediaTagDrag'
import {pendingFolderCrumbs} from '@/utils/pendingFolderCrumbs'
import {collapseBreadcrumbs} from '@/utils/collapseBreadcrumbs'
import {
  readFoldersPageState,
  resolveSavedPath,
  resolveSavedPresenceFilter,
  resolveSavedViewMode,
  writeFoldersPageState,
  type FoldersViewMode,
} from '@/utils/foldersPageState'
import {useFolderNameDialog} from '@/composable/useFolderNameDialog'
import {usePendingFileIngest} from '@/composable/usePendingFileIngest'
import {applySelectedAutoContinue, useInlineAutoContinue} from '@/composable/useInlineAutoContinue'
import {findFieldTextInput} from '@/utils/inlineAutoContinue'
import {resolveFoldersPageKey} from '@/utils/foldersHotkeys'
import {
  buildFolderContextMenu,
  buildFsFileContextMenu,
  folderNameFromPath,
  type FoldersMenuActions,
} from '@/utils/foldersContextMenus'

type Breadcrumb = {
  path: string
  name: string
}

const {t} = useI18n()
const route = useRoute()
const router = useRouter()
const {mdAndDown} = useDisplay()
const appStore = useAppStore()
const itemsStore = useItemsStore()
const {preview: previewFile} = useFilePreview()
const registrationStore = useRegistrationStore()
const contextMenuStore = useContextMenu()
const dialogsStore = useDialogsStore()
const appShell = useAppShell()
const eventBus = useEventBus()
const {transferTagToMedia} = useMediaTagTransfer()
const {focused: browserFocus, setFocus, clearFocus} = useFoldersBrowserFocus()
const playerStore = usePlayerStore()
const fsSelection = useFsBrowseSelection()
const fsQueue = useFsOperationsQueue()

const loading = ref(false)
const currentPath = ref<string | null>(null)
const parentPath = ref<string | null>(null)
const breadcrumbs = ref<Breadcrumb[]>([])
const folders = ref<FolderBrowseTileModel[]>([])
const media = ref<MediaItem[]>([])
const searchQuery = ref('')
const searchFieldRef = ref<{ $el?: HTMLElement } | null>(null)
const sort = ref<FolderBrowseSort>('name-asc')
// The menu has one "Name" entry; the direction button picks asc/desc.
const sortParam = computed({
  get: (): 'name' | 'count' | 'date' => (sort.value === 'count' || sort.value === 'date' ? sort.value : 'name'),
  set: (value) => {
    if (value === 'name') {
      if (sort.value !== 'name-asc' && sort.value !== 'name-desc') sort.value = 'name-asc'
      return
    }
    sort.value = value
  },
})
const savedFoldersPageState = readFoldersPageState()
const foldersViewMode = ref<FoldersViewMode>(resolveSavedViewMode(savedFoldersPageState))
const presenceFilter = ref<PresenceFilter>(resolveSavedPresenceFilter(savedFoldersPageState))
const showAppearancePanel = ref(false)
const showFiltersPanel = ref(savedFoldersPageState.showFiltersPanel === true)
const folderTagsByPath = ref<Record<string, FolderBrowseTagChip[]>>({})
const tagFilterId = ref<number | null>(null)
const coverUrlByMediaId = ref<Record<number, string>>({})
const coverMediaTypeById = ref<Record<string, number>>({})
const currentTagsMenuOpen = ref(false)
const contextTagsMenuOpen = ref(false)
const contextTagsPath = ref('')
const folderTagsManagerOpen = ref(false)
const contextTagsActivator = ref<HTMLButtonElement | null>(null)

const showHidden = ref(false)
const places = ref<BrowsePlace[]>([])
const remotePlaces = ref<BrowsePlace[]>([])
const isRemoteBrowse = computed(() => isRemoteFolderPath(currentPath.value || pathFromQuery.value))
const fsParentPath = ref<string | null>(null)
const fsRootPath = ref<string | null>(null)
const fsEntries = ref<FsBrowseEntry[]>([])
const pendingFiles = ref<FsBrowseEntry[]>([])
const missingMedia = ref<MediaItem[]>([])
const fsError = ref('')
const fsTruncated = ref(false)

// Folder-picker dialog state
const folderPickerOpen = ref(false)
const folderPickerOperation = ref<'copy' | 'move'>('copy')
const folderPickerEntries = ref<{path: string; name: string}[]>([])


const clipboardEntriesContainerRef = ref<HTMLElement | null>(null)
const clipboardOverflowCount = ref(0)
const dockHost = FLOATING_BOTTOM_DOCK_HOST

function recalcClipboardOverflow() {
  clipboardOverflowCount.value = recalcChipBarOverflow(clipboardEntriesContainerRef.value, {
    chipSelector: ':scope > .folders-page__clipboard-entry:not(.folders-page__clipboard-entry--more)',
    moreSelector: '.folders-page__clipboard-entry--more',
  })
}


/** Only name sorting has a direction; count and date are always newest/largest first. */
const sortHasDirection = computed(() => sort.value === 'name-asc' || sort.value === 'name-desc')
const toggleSortDir = () => {
  if (!sortHasDirection.value) return
  sort.value = sort.value === 'name-asc' ? 'name-desc' : 'name-asc'
}

const pickerOptions = computed(() => [
  pickerOption('name', t('common.name'), 'sort-alphabetical-variant'),
  pickerOption('count', t('folders_browser.sort_count'), 'file-multiple-outline'),
  pickerOption('date', t('folders_browser.sort_date'), 'calendar-plus'),
])

const presenceOptions = computed(() => [
  {value: 'all' as const, title: t('folders_browser.presence_all'), icon: 'mdi-folder-multiple-outline'},
  {value: 'library' as const, title: t('folders_browser.presence_library'), icon: 'mdi-bookshelf'},
  {value: 'new' as const, title: t('folders_browser.presence_new'), icon: 'mdi-file-outline'},
])

const visibleMediaTypes = computed(() =>
  (appStore.mediaTypes || []).filter((item) => !item.hidden),
)

/** All file extensions accepted by any non-hidden media type, as a comma-separated string. */
const allMediaExtensions = computed(() => {
  const parts = new Set<string>()
  for (const mt of visibleMediaTypes.value) {
    for (const ext of parseMediaTypeExtensions(mt.extensions)) {
      parts.add(ext)
    }
  }
  return [...parts].join(',')
})

const mediaTypeId = computed((): number | null => {
  const raw = route.query.mediaTypeId
  const value = Array.isArray(raw) ? raw[0] : raw
  if (value == null || value === '') return null
  const id = Number(value)
  return Number.isFinite(id) && id > 0 ? id : null
})

/** Extensions accepted by the active type filter, or every visible media type. */
const browseExtensions = computed(() => {
  if (mediaTypeId.value != null) {
    const mediaType = findMediaTypeById(appStore.mediaTypes, mediaTypeId.value)
    if (mediaType) return parseMediaTypeExtensions(mediaType.extensions).join(',')
  }
  return allMediaExtensions.value
})

const pathFromQuery = computed((): string | null => {
  const raw = route.query.path
  const value = Array.isArray(raw) ? raw[0] : raw
  if (value == null || value === '') return null
  return String(value)
})

const canGoUp = computed(() => canGoFolderUp({
  parentPath: parentPath.value,
  fsParentPath: fsParentPath.value,
  hasFsRoot: Boolean(fsRootPath.value),
  currentPath: currentPath.value,
}))
const folderHistory = ref(emptyFolderNavHistory())
let suppressFolderHistory = false

const canGoBack = computed(() => canGoFolderHistoryBack(folderHistory.value))
const canGoForward = computed(() => canGoFolderHistoryForward(folderHistory.value))

function recordFolderHistory(path: string | null) {
  if (suppressFolderHistory) {
    suppressFolderHistory = false
    return
  }
  folderHistory.value = recordFolderNavPath(folderHistory.value, path)
}

async function goHistoryBack() {
  if (!canGoBack.value || !await confirmLeave()) return
  const stepped = stepFolderNavHistory(folderHistory.value, -1)
  if (!stepped) return
  suppressFolderHistory = true
  folderHistory.value = stepped.history
  navigateTo(stepped.path)
}

async function goHistoryForward() {
  if (!canGoForward.value || !await confirmLeave()) return
  const stepped = stepFolderNavHistory(folderHistory.value, 1)
  if (!stepped) return
  suppressFolderHistory = true
  folderHistory.value = stepped.history
  navigateTo(stepped.path)
}

const fsFiles = computed(() => {
  const filteredPending = filterUnifiedPendingFiles(pendingFiles.value, searchQuery.value)
  return sortUnifiedPendingFiles(filteredPending, sort.value)
})

const addablePendingCount = computed(() =>
  pendingFiles.value.filter((entry) => entry.addable && !entry.inLibrary).length,
)

const addablePendingPaths = computed(() => {
  const paths = new Set<string>()
  for (const file of pendingFiles.value) if (file.addable) paths.add(file.path)
  return paths
})

const selectedAddableCount = computed(() => {
  let count = 0
  for (const entry of fsSelection.selectedEntries) {
    if (entry.kind === 'fs-file' && addablePendingPaths.value.has(entry.path)) count++
  }
  return count
})

const filtered = computed(() => {
  let result = filterAndSortFolderBrowse(
    folders.value,
    media.value,
    {query: searchQuery.value, sort: sort.value},
  )

  if (tagFilterId.value != null) {
    result = {
      ...result,
      folders: result.folders.filter((folder) =>
        (folderTagsByPath.value[canonicalizeFolderTagPath(folder.path)] || [])
          .some((chip) => chip.tagId === tagFilterId.value),
      ),
    }
  }

  return result
})

const visibleFolders = computed(() => filtered.value.folders)

const visibleMedia = computed(() => filtered.value.media as MediaItem[])

const folderSearchCandidates = computed(() => {
  const names: string[] = []
  const seen = new Set<string>()
  const push = (value: unknown) => {
    const text = String(value ?? '').trim()
    if (!text) return
    const key = text.toLocaleLowerCase()
    if (seen.has(key)) return
    seen.add(key)
    names.push(text)
  }
  for (const folder of folders.value) push(folder.name)
  for (const item of media.value) push(item.name)
  // Use the unfiltered pending list so the typed prefix is not limited by the current query.
  for (const file of pendingFiles.value) push(file.name)
  return names
})

const {tryAcceptKeydown: tryAcceptFolderSearchContinuation} = useInlineAutoContinue({
  query: searchQuery,
  candidates: folderSearchCandidates,
  prefer: 'shortest',
  inputEl: () => findFieldTextInput(searchFieldRef.value?.$el ?? null),
})

function onFolderSearchInput(value: string | null): void {
  const next = value ?? ''
  searchQuery.value = applySelectedAutoContinue(
    searchQuery.value,
    next,
    folderSearchCandidates.value,
    searchFieldRef.value?.$el ?? null,
    {prefer: 'shortest'},
  )
}

function onFolderSearchKeydown(event: KeyboardEvent): void {
  tryAcceptFolderSearchContinuation(event)
}

const entryCount = computed(() =>
  visibleFolders.value.length
    + visibleMedia.value.length
    + fsFiles.value.length
    + missingMedia.value.length,
)

const pageRoot = ref<HTMLElement | null>(null)
const cardMarqueeEnabled = computed(() => !loading.value && entryCount.value > 0)
const {active: cardMarqueeActive, boxStyle: cardMarqueeStyle} = useCardMarqueeSelection({
  root: pageRoot,
  enabled: cardMarqueeEnabled,
  surface: 'folders',
})

const activeFiltersCount = computed(() => {
  let count = 0
  if (mediaTypeId.value != null) count += 1
  if (tagFilterId.value != null) count += 1
  if (searchQuery.value.trim()) count += 1
  return count
})

// While a folder is loading (slow for network sources) the server breadcrumbs of the
// previous folder are stale, so show the requested path instead. The segments are
// disabled during loading, so the address cannot be changed until the listing arrives.
const shownCrumbs = computed((): Breadcrumb[] => {
  const target = pathFromQuery.value
  if (!loading.value || !target) return breadcrumbs.value
  const last = breadcrumbs.value[breadcrumbs.value.length - 1]
  if (last?.path === target) return breadcrumbs.value
  return pendingFolderCrumbs(target, [
    ...places.value.map(place => ({path: place.path, name: placeLabel(place)})),
    ...remotePlaces.value.map(place => ({path: place.path, name: place.name})),
  ])
})
const collapsedCrumbs = computed(() => collapseBreadcrumbs(shownCrumbs.value, {
  maxVisible: 4,
  keepStart: 1,
  keepEnd: 2,
}))
const shownCurrentPath = computed(() => (loading.value && pathFromQuery.value) || currentPath.value)

const pageTitle = computed(() => {
  if (!shownCurrentPath.value) return t('navigation.folders')
  const last = shownCrumbs.value[shownCrumbs.value.length - 1]
  return last?.name || t('navigation.folders')
})

const fsSelectionSelectedFolderPaths = computed(() => {
  const s = new Set<string>()
  for (const e of fsSelection.selectedEntries) {
    if (e.kind === 'folder') s.add(e.path)
  }
  return s
})

const fsSelectionSelectedFsFilePaths = computed(() => {
  const s = new Set<string>()
  for (const e of fsSelection.selectedEntries) {
    if (e.kind === 'fs-file') s.add(e.path)
  }
  return s
})

type ClipboardChip = {
  key: string
  name: string
  icon: string
}

function clipboardMediaLabel(item: MediaItem): string {
  if (item.basename) return String(item.basename)
  if (item.path) {
    const parts = String(item.path).split(/[/\\]/).filter(Boolean)
    return parts[parts.length - 1] || String(item.path)
  }
  return item.name || `#${item.id}`
}

const clipboardMediaById = computed(() => {
  const map = new Map<number, MediaItem>()
  for (const item of visibleMedia.value) map.set(Number(item.id), item)
  for (const item of (itemsStore.entities || []) as MediaItem[]) {
    const id = Number(item.id)
    if (!map.has(id)) map.set(id, item)
  }
  return map
})

const clipboardChips = computed<ClipboardChip[]>(() => {
  const chips: ClipboardChip[] = []
  for (const entry of fsSelection.selectedEntries) {
    chips.push({
      key: `fs:${entry.path}`,
      name: entry.name,
      icon: entry.kind === 'folder' ? 'mdi-folder-outline' : 'mdi-file-outline',
    })
  }
  for (const rawId of itemsStore.selection) {
    const id = Number(rawId)
    if (!Number.isFinite(id)) continue
    const item = clipboardMediaById.value.get(id)
    chips.push({
      key: `media:${id}`,
      name: item ? clipboardMediaLabel(item) : `#${id}`,
      icon: 'mdi-play-box-outline',
    })
  }
  return chips
})

const clipboardTotalCount = computed(() => clipboardChips.value.length)

/** Rendering a Vuetify chip per selected entry makes each click O(selection); the "+N" chip covers the rest. */
const CLIPBOARD_CHIP_RENDER_LIMIT = 40
const clipboardRenderedChips = computed(() => clipboardChips.value.slice(0, CLIPBOARD_CHIP_RENDER_LIMIT))
const clipboardMoreCount = computed(() =>
  clipboardOverflowCount.value + Math.max(0, clipboardChips.value.length - CLIPBOARD_CHIP_RENDER_LIMIT),
)

function clearClipboardSelection() {
  fsSelection.clearSelection()
  itemsStore.selection = []
  itemsStore.selected_last = null
  itemsStore.selectionAnchor = null
}

const currentFolderTags = computed(() => {
  if (!currentPath.value) return []
  return folderTagsByPath.value[canonicalizeFolderTagPath(currentPath.value)] || []
})

const uniqueFolderTagChips = computed(() => {
  const byId = new Map<number, FolderBrowseTagChip>()
  for (const folder of folders.value) {
    const chips = folderTagsByPath.value[canonicalizeFolderTagPath(folder.path)] || []
    for (const chip of chips) {
      if (!byId.has(chip.tagId)) byId.set(chip.tagId, chip)
    }
  }
  return [...byId.values()].sort((a, b) => a.name.localeCompare(b.name))
})

const prefetchMediaType = computed(() => {
  const id = mediaTypeId.value
  if (id == null) return null
  return findMediaTypeById(appStore.mediaTypes, id)
})

useItemsThumbPrefetch({
  items: computed(() => visibleMedia.value),
  itemsType: computed(() => 'media' as const),
  mediaType: prefetchMediaType,
})

function mediaTypeTitle(mediaType: MediaType) {
  return getMediaTypeName(mediaType, t)
}

async function navigateTo(path: string | null) {
  if (!await confirmLeave()) return
  writeFoldersPageState({path, libraryPath: path, filesystemPath: path || undefined})
  itemsStore.clearSelection()
  clearFocus()
  fsSelection.clearSelection()
  const query: Record<string, string> = {}
  if (path) query.path = path
  if (mediaTypeId.value != null) query.mediaTypeId = String(mediaTypeId.value)
  void router.push({path: '/folders', query})
}

function setMediaTypeFilter(id: number | null) {
  const query: Record<string, string> = {}
  if (pathFromQuery.value) query.path = pathFromQuery.value
  if (id != null) query.mediaTypeId = String(id)
  void router.push({path: '/folders', query})
}

function goUp() {
  if (!canGoUp.value) return
  if (fsRootPath.value) {
    if (fsParentPath.value) {
      navigateTo(fsParentPath.value)
      return
    }
    // Filesystem browse root → library folders list
    if (currentPath.value) {
      navigateTo(null)
    }
    return
  }
  const next = fsParentPath.value || parentPath.value
  if (!next) return
  navigateTo(next)
}

function openAddMedia() {
  appShell.showAddMediaDialog({
    browsePath: currentPath.value || undefined,
  })
}

function revealPath(folderPath: string) {
  void openPath(folderPath, true)
}

// Filesystem browse mode functions

const knownPlaceIds = new Set([
  'home', 'desktop', 'documents', 'downloads',
  'videos', 'pictures', 'music', 'computer', 'network',
])

const LIBRARY_PLACE_ID = 'library'

function placeLabel(place: BrowsePlace): string {
  if (knownPlaceIds.has(place.id)) {
    return t(`media.adding.place_${place.id}`)
  }
  return place.name || place.path
}

const activePlaceId = computed(() => {
  const current = currentPath.value
  if (!current) return LIBRARY_PLACE_ID
  const matches = [...places.value, ...remotePlaces.value]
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

function onSelectPlace(path: string | null) {
  navigateTo(path)
}

const {
  open: createFolderOpen,
  mode: nameDialogMode,
  name: createFolderName,
  busy: createFolderBusy,
  error: createFolderError,
  inputRef: createFolderInputRef,
  title: nameDialogTitle,
  label: nameDialogLabel,
  icon: nameDialogIcon,
  openCreateFolder: openCreateFolderDialog,
  openCreateFile: openCreateFileDialog,
  openRename: openRenameDialog,
  focusInput: focusCreateFolderInput,
  submit: submitCreateFolder,
} = useFolderNameDialog({
  t,
  currentPath,
  isRemoteBrowse,
  onCreated: () => loadBrowse(),
  onRenamed: async (target, renamedPath) => {
    const wasFocused = browserFocus.value
    await loadBrowse()
    if (wasFocused?.kind === 'folder' && wasFocused.path === target.path) {
      setFocus({kind: 'folder', path: renamedPath})
    } else if (wasFocused?.kind === 'pending' && wasFocused.path === target.path) {
      const entry = pendingFiles.value.find((file) => file.path === renamedPath)
      if (entry) onFocusPendingFile(entry)
      else clearFocus()
    }
  },
})

async function loadPlaces() {
  try {
    const {data} = await typedApi.listBrowsePlaces()
    places.value = data.places
  } catch {
    places.value = []
  }
  try {
    remotePlaces.value = await listRemotePlaces(t('drive.title'))
  } catch {
    remotePlaces.value = []
  }
}

function addCurrentFolder() {
  const paths = pendingFiles.value.filter((entry) => entry.addable).map((entry) => entry.path)
  if (!paths.length) {
    setNotification({type: 'info', title: t('folders_browser.no_addable_files')})
    return
  }
  appShell.showAddMediaDialog({
    paths: paths.join('\n'),
    browsePath: currentPath.value || undefined,
  })
}

function addSelectedToLibrary() {
  const paths = fsSelection.selectedEntries
    .filter((entry) => entry.kind === 'fs-file')
    .filter((entry) => pendingFiles.value.some((file) => file.path === entry.path && file.addable))
    .map((entry) => entry.path)
  if (!paths.length) {
    setNotification({type: 'info', title: t('folders_browser.no_addable_files')})
    return
  }
  appShell.showAddMediaDialog({
    paths: paths.join('\n'),
    browsePath: currentPath.value || undefined,
  })
}

async function playAllInPath(folderPath: string) {
  const inCurrent = canonicalizeFolderTagPath(folderPath) === canonicalizeFolderTagPath(currentPath.value)
  if (inCurrent) {
    const localVideos = media.value.filter((item) =>
      isVideoMediaType(findMediaTypeById(appStore.mediaTypes, item.mediaTypeId)),
    )
    if (localVideos.length) {
      await itemsStore.playVideo({video: localVideos[0], videos: localVideos, player: 'default'})
      return
    }
  }

  try {
    const {data} = await typedApi.getMediaIds({
      mediaTypeId: mediaTypeId.value,
      filters: [{
        id: null,
        active: true,
        lock: false,
        note: null,
        param: 'path',
        type: 'string',
        cond: 'under folder',
        val: folderPath,
      }],
    })
    const ids = (data.ids || []).map(Number).filter((id) => Number.isFinite(id))
    if (!ids.length) return
    const basics = await typedApi.getMediaBasics({ids})
    const videos = (basics.data.items || []).filter((item) =>
      isVideoMediaType(findMediaTypeById(appStore.mediaTypes, item.mediaTypeId)),
    ) as MediaItem[]
    if (!videos.length) return
    itemsStore.entities = videos
    itemsStore.navigationItems = videos
    await itemsStore.playVideo({video: videos[0], videos, player: 'default'})
  } catch (error) {
    console.error('Failed to play folder videos', error)
  }
}

function syncPlaylist(items: MediaItem[]) {
  itemsStore.type = 'media'
  itemsStore.environment.media_type_id = mediaTypeId.value
  // Card/icons grids need standard media view so Item hover/big preview work.
  // Folders list mode uses a custom list row, not itemsStore view 5.
  if (foldersViewMode.value !== 'list') {
    itemsStore.view = 1
  }
  itemsStore.entities = items
  itemsStore.navigationItems = items
  itemsStore.itemsOnPage = items
  itemsStore.totalFiltered = items.length
}

async function reloadFolderTags() {
  const paths = [
    currentPath.value,
    ...folders.value.map((folder) => folder.path),
  ]
    .flatMap((path) => folderTagLookupPaths(path))
    .filter(Boolean)

  if (!paths.length) {
    folderTagsByPath.value = {}
    return
  }

  try {
    const res = await typedApi.getTagsInFoldersByPaths(paths)
    const next: Record<string, FolderBrowseTagChip[]> = {}
    for (const [path, rows] of Object.entries(res.data || {})) {
      const key = canonicalizeFolderTagPath(path)
      next[key] = (rows || []).map((row) => {
        const tag = (row as {tag?: {name?: string; color?: string | null}}).tag
        return {
          tagId: Number(row.tagId),
          name: String(tag?.name || row.tagId),
          color: tag?.color ?? null,
        }
      }).filter((row) => row.tagId && row.name)
    }
    folderTagsByPath.value = next
  } catch (error) {
    console.error(error)
  }
}

function buildCoverUrls(nextFolders: FolderBrowseTileModel[]) {
  const map: Record<number, string> = {}
  const typeById = coverMediaTypeById.value
  const mediaPath = appStore.mediaPath || ''
  for (const folder of nextFolders) {
    for (const id of folder.coverMediaIds || []) {
      const mediaTypeId = typeById[String(id)]
      const mediaType = mediaTypeId ? findMediaTypeById(appStore.mediaTypes, mediaTypeId) : null
      const assetFolder = getMediaDeleteAssetFolder(mediaType) || 'videos'
      const url = resolveMediaThumbDisplayUrl(
        mediaPath,
        assetFolder,
        id,
        'thumbs',
        {maxEdge: CARD_THUMB_MAX_EDGE},
      )
      if (url) map[id] = url
    }
  }
  coverUrlByMediaId.value = map
}

async function applyLibraryBrowse(data: {
  currentPath?: string | null
  parentPath?: string | null
  breadcrumbs?: Breadcrumb[]
  folders?: FolderBrowseTileModel[]
  media?: MediaItem[]
  coverMediaTypeById?: Record<string, number>
}) {
  currentPath.value = data.currentPath ?? pathFromQuery.value
  writeFoldersPageState({
    path: currentPath.value,
    libraryPath: currentPath.value,
    filesystemPath: currentPath.value || undefined,
  })
  parentPath.value = data.parentPath ?? null
  breadcrumbs.value = Array.isArray(data.breadcrumbs) ? data.breadcrumbs : []
  folders.value = (Array.isArray(data.folders) ? data.folders : []).map((folder) => ({
    ...folder,
    newCount: folder.newCount || 0,
  }))
  media.value = (Array.isArray(data.media) ? data.media : []) as MediaItem[]
  coverMediaTypeById.value = data.coverMediaTypeById || {}
  buildCoverUrls(folders.value)
  syncPlaylist(media.value)
  await reloadFolderTags()
}

/** Network connection folders: their sub-folders and media files; files already in the library open as cards. */
async function loadRemoteBrowse(targetPath: string) {
  pendingFiles.value = []
  missingMedia.value = []
  media.value = []
  folderTagsByPath.value = {}
  syncPlaylist([])
  try {
    const result = await listRemoteDirectory(targetPath, {
      showHidden: showHidden.value,
      extensions: browseExtensions.value,
    })
    currentPath.value = result.currentPath
    parentPath.value = result.parentPath
    fsParentPath.value = result.parentPath
    fsRootPath.value = result.rootPath
    fsTruncated.value = result.truncated
    writeFoldersPageState({
      path: result.currentPath,
      libraryPath: result.currentPath,
      filesystemPath: result.currentPath,
    })
    const toFsEntry = (entry: (typeof result.files)[number]): FsBrowseEntry => ({
      name: entry.name,
      path: entry.path,
      isDirectory: entry.isDirectory,
      size: entry.size,
      mtimeMs: entry.mtimeMs,
      extension: entry.extension,
      inLibrary: entry.inLibrary,
      addable: entry.addable,
      mediaId: entry.mediaId,
    })
    const presence = presenceFilter.value
    const libraryIds = presence === 'new'
      ? []
      : result.files.filter((entry) => entry.mediaId != null).map((entry) => Number(entry.mediaId))
    const pending = presence === 'library'
      ? []
      : result.files.filter((entry) => !entry.inLibrary && entry.addable).map(toFsEntry)
    fsEntries.value = [...result.folders.map(toFsEntry), ...pending]
    pendingFiles.value = pending
    folders.value = result.folders.map((entry) => ({
      path: entry.path,
      name: entry.name,
      mediaCount: 0,
      newCount: 0,
      coverMediaIds: [],
    }))
    breadcrumbs.value = result.rootPath ? await resolveRemoteBreadcrumbs(result.currentPath, result.rootPath) : []
    buildCoverUrls(folders.value)
    if (libraryIds.length) {
      try {
        const basics = await typedApi.getMediaBasics({ids: libraryIds})
        media.value = (basics.data.items || []) as MediaItem[]
      } catch (error) {
        console.error('Failed to load indexed media cards', error)
      }
    }
    syncPlaylist(media.value)
  } catch (error) {
    currentPath.value = targetPath
    parentPath.value = null
    fsParentPath.value = null
    fsRootPath.value = null
    fsTruncated.value = false
    fsEntries.value = []
    folders.value = []
    breadcrumbs.value = []
    fsError.value = remoteSourceErrorMessage(error, t)
  }
}

async function loadBrowse() {
  if (!appStore.localhost || !appStore.is_app_ready) return

  loading.value = true
  fsError.value = ''
  if (!places.value.length) void loadPlaces()

  try {
    const targetPath = pathFromQuery.value

    if (!targetPath) {
      fsEntries.value = []
      pendingFiles.value = []
      missingMedia.value = []
      fsParentPath.value = null
      fsRootPath.value = null
      fsTruncated.value = false
      try {
        const {data} = await typedApi.folderBrowse({
          path: null,
          mediaTypeId: mediaTypeId.value,
        })
        await applyLibraryBrowse(data)
        if (presenceFilter.value === 'new') {
          folders.value = []
          media.value = []
          pendingFiles.value = []
          syncPlaylist([])
        }
      } catch (error) {
        console.error('Failed to browse library folders', error)
        currentPath.value = null
        parentPath.value = null
        breadcrumbs.value = []
        folders.value = []
        media.value = []
        syncPlaylist([])
      }
      return
    }

    if (isRemoteFolderPath(targetPath)) {
      await loadRemoteBrowse(targetPath)
      return
    }

  const [libraryResult, diskResult] = await Promise.allSettled([
    typedApi.folderBrowse({
      path: targetPath,
      mediaTypeId: mediaTypeId.value,
    }),
    typedApi.listBrowseDirectory({
      path: targetPath,
      extensions: browseExtensions.value,
      showHidden: showHidden.value,
    }),
  ])

  let libraryFolders: FolderBrowseTileModel[] = []
  let libraryMedia: MediaItem[] = []
  if (libraryResult.status === 'fulfilled') {
    await applyLibraryBrowse(libraryResult.value.data)
    libraryFolders = folders.value
    libraryMedia = media.value
  } else {
    console.error('Failed to browse library folders', libraryResult.reason)
    currentPath.value = targetPath
    parentPath.value = null
    breadcrumbs.value = []
    folders.value = []
    media.value = []
  }

  if (diskResult.status !== 'fulfilled') {
    const err = diskResult.reason as {response?: {status?: number; data?: {message?: string}}; message?: string}
    // Indexed parents may sit outside the permitted disk roots. Keep only the catalog view.
    if (err?.response?.status === 403) {
      if (!libraryFolders.length && !libraryMedia.length) fsError.value = t('folders_browser.browser_load_error')
    } else {
      fsError.value = folderOperationErrorText(err, t, t('folders_browser.browser_load_error'))
    }
    fsEntries.value = []
    pendingFiles.value = []
    missingMedia.value = []
    fsParentPath.value = null
    fsRootPath.value = null
    fsTruncated.value = false
    syncPlaylist(media.value)
    await reloadFolderTags()
    return
  }

  const disk = diskResult.value.data
  currentPath.value = disk.currentPath || targetPath
  writeFoldersPageState({
    path: currentPath.value,
    libraryPath: currentPath.value,
    filesystemPath: currentPath.value,
  })
  fsParentPath.value = disk.parentPath
  fsRootPath.value = disk.rootPath
  fsTruncated.value = disk.truncated
  if (disk.parentPath) parentPath.value = disk.parentPath

  const diskFolders: FsBrowseEntry[] = []
  const diskFiles: FsBrowseEntry[] = []
  for (const entry of disk.entries) {
    const fsEntry: FsBrowseEntry = {
      name: entry.name,
      path: entry.path,
      isDirectory: entry.isDirectory,
      size: entry.size,
      mtimeMs: entry.mtimeMs,
      extension: entry.extension,
      inLibrary: entry.inLibrary,
      addable: entry.addable,
      mediaId: entry.mediaId,
    }
    if (entry.isDirectory) diskFolders.push(fsEntry)
    else diskFiles.push(fsEntry)
  }
  fsEntries.value = [...diskFolders, ...diskFiles]

  if (disk.rootPath && disk.currentPath) {
    const separator = disk.rootPath.includes('\\') ? '\\' : '/'
    const relative = disk.currentPath === disk.rootPath
      ? ''
      : disk.currentPath.slice(disk.rootPath.length).replace(/^[/\\]+/, '')
    const parts = relative ? relative.split(/[/\\]/).filter(Boolean) : []
    const items: Breadcrumb[] = []
    let cursor = disk.rootPath
    items.push({
      name: cursor.replace(/[/\\]+$/, '').split(/[/\\]/).filter(Boolean).pop() || cursor,
      path: cursor,
    })
    for (const part of parts) {
      cursor = cursor.endsWith('/') || cursor.endsWith('\\')
        ? `${cursor}${part}`
        : `${cursor}${separator}${part}`
      items.push({name: part, path: cursor})
    }
    breadcrumbs.value = items
  }

  const merged = mergeUnifiedFolderBrowse({
    diskFolders,
    diskFiles,
    libraryFolders,
    libraryMedia,
    presence: presenceFilter.value,
    includeMissing: !disk.truncated,
  })

  folders.value = merged.folders
  const mediaById = new Map(libraryMedia.map((item) => [item.id, item]))
  const indexed: MediaItem[] = []
  const unresolvedIds: number[] = []
  for (const id of merged.mediaIds) {
    const item = mediaById.get(id)
    if (item) indexed.push(item)
    else unresolvedIds.push(id)
  }
  if (unresolvedIds.length) {
    try {
      const basics = await typedApi.getMediaBasics({ids: unresolvedIds})
      indexed.push(...((basics.data.items || []) as MediaItem[]))
    } catch (error) {
      console.error('Failed to load indexed media cards', error)
    }
  }
  media.value = indexed
  pendingFiles.value = merged.pending
  const missingIds = merged.missingMediaIds
  missingMedia.value = missingIds
    .map((id) => mediaById.get(id))
    .filter((item): item is MediaItem => Boolean(item))

  coverMediaTypeById.value = libraryResult.status === 'fulfilled'
    ? libraryResult.value.data.coverMediaTypeById || coverMediaTypeById.value
    : coverMediaTypeById.value
  buildCoverUrls(folders.value)
  syncPlaylist(media.value)
  await reloadFolderTags()
  } finally {
    loading.value = false
  }
}

function toggleFolderSelectFromMenu(folder: FolderBrowseTileModel) {
  if (!itemsStore.isSelect) {
    itemsStore.isSelect = true
  }
  fsSelection.toggleFolder(folder)
}

const folderMenuActions: Omit<FoldersMenuActions, 'toggleFolderSelect'> = {
  openFolder: (path) => navigateTo(path),
  playAll: (path) => { void playAllInPath(path) },
  copyName: (name) => {
    void copyToClipboard(name, {successText: t('folders_browser.copy_names_done', {count: 1})})
  },
  copyPath: (path) => { void copyToClipboard(path) },
  editFolderTags: (path) => { void openTagsForPath(path) },
  reveal: (path) => revealPath(path),
  rename: (target) => openRenameDialog(target),
  copyTo: (entries) => { void onCopySelectedTo(entries) },
  moveTo: (entries) => { void onMoveSelectedTo(entries) },
  deleteFolder: (path) => { void deleteFolderWithConfirm(path) },
  deleteSelected: () => { void onDeleteSelected() },
  copySelectedNames: () => { void onCopyNames() },
  addSelectedToLibrary: () => addSelectedToLibrary(),
  pendingFile: (path, action) => { void ensurePendingAction(path, action) },
}

function onFolderContextMenu(event: MouseEvent, folderPath: string) {
  setFocus({kind: 'folder', path: folderPath})
  const folder: FolderBrowseTileModel = {path: folderPath, name: folderNameFromPath(folderPath), mediaCount: 0}
  const selected = fsSelection.isSelected(folderPath)
  const content = buildFolderContextMenu(t, {
    path: folderPath,
    selected,
    selectionActive: itemsStore.isSelect && selected && fsSelection.selectedEntries.length > 1,
  }, {...folderMenuActions, toggleFolderSelect: () => toggleFolderSelectFromMenu(folder)})
  contextMenuStore.showContextMenu({content, x: event.clientX, y: event.clientY})
}

function onFsFileContextMenu(event: MouseEvent, entry: FsBrowseEntry) {
  fsSelection.selectFsFile(entry)
  onFocusPendingFile(entry)
  const content = buildFsFileContextMenu(t, {
    path: entry.path,
    name: entry.name,
    selectionCount: fsSelection.selectedEntries.length,
  }, {...folderMenuActions, toggleFolderSelect: () => {}})
  contextMenuStore.showContextMenu({content, x: event.clientX, y: event.clientY})
}

function onFocusPendingFile(entry: FsBrowseEntry) {
  setFocus({
    kind: 'pending',
    path: entry.path,
    name: entry.name,
    size: entry.size,
    extension: entry.extension,
  })
  itemsStore.clearInspectorFocus()
}

function onAddPendingFile(entry: FsBrowseEntry) {
  void ensurePendingAction(entry.path, 'add')
}

const {ingestingPaths, ensureInLibrary} = usePendingFileIngest({
  t,
  media,
  pendingFiles,
  presenceFilter,
  onMediaChanged: syncPlaylist,
})

async function ensurePendingAction(filePath: string, action: 'add' | 'edit' | 'play') {
  if (action === 'play') {
    const entry = pendingFiles.value.find(file => file.path === filePath)
    if (entry) await previewFile(entry)
    return
  }
  const item = await ensureInLibrary(filePath)
  if (!item) return
  setFocus({kind: 'media', id: Number(item.id)})
  itemsStore.focusForInspector(item)
  if (action === 'edit') {
    const mediaType = findMediaTypeById(appStore.mediaTypes, item.mediaTypeId)
    dialogsStore.editMedia(item, mediaType ?? undefined)
    return
  }
}

async function onPendingTagDrop(
  entry: FsBrowseEntry,
  payload: MediaTagDragPayload,
  mode: 'copy' | 'move',
  tags: Array<{tagId: number; metaId: number; name: string; icon?: string | null; color?: string | null}> = [],
) {
  const item = await ensureInLibrary(entry.path)
  if (!item) return
  setFocus({kind: 'media', id: Number(item.id)})
  itemsStore.focusForInspector(item)
  const batch = tags.length > 1 ? tags : [payload]
  let added = 0
  let already = 0
  for (const tag of batch) {
    const result = await transferTagToMedia({
      tagId: tag.tagId,
      metaId: tag.metaId,
      sourceMediaId: 'sourceMediaId' in tag ? Number(tag.sourceMediaId) : 0,
      name: tag.name,
      icon: tag.icon,
      color: tag.color,
    }, Number(item.id), batch.length > 1 ? 'copy' : mode)
    if (result.ok) added++
    else if (result.reason === 'already_had') already++
  }
  if (added > 0) {
    setNotification({
      type: 'success',
      text: batch.length > 1
        ? t('notifications_text.tags_added_count', {count: added})
        : mode === 'move'
          ? t('items.tag_moved', {name: payload.name || ''})
          : t('items.tag_copied', {name: payload.name || ''}),
      filePath: item.path,
    })
    return
  }
  if (already > 0) {
    setNotification({
      type: 'info',
      text: t('items.tag_already_on_card', {name: payload.name || ''}),
      filePath: item.path,
    })
  }
}

function onToggleFolderSelect(folder: FolderBrowseTileModel) {
  fsSelection.toggleFolder(folder)
}

function onToggleFsFileSelect(entry: FsBrowseEntry) {
  fsSelection.toggleFsFile(entry)
}

async function onCopyNames() {
  const names = clipboardChips.value.map((chip) => chip.name).filter(Boolean)
  if (!names.length) return
  await copyToClipboard(names.join('\n'), {
    successText: t('folders_browser.copy_names_done', {count: names.length}),
  })
}

async function onDeleteSelected(entriesOverride?: {path: string; name: string}[]) {
  const entries = entriesOverride ?? fsSelection.selectedEntries.map((e) => ({
    path: e.path,
    name: e.name,
  }))
  if (!entries.length) return

  dialogsStore.confirm.variant = 'delete'
  dialogsStore.confirm.checkBox = false
  dialogsStore.confirm.text = t('folders_browser.delete_selected_confirm', {count: entries.length})
  const deleteEntries = async () => {
    await fsQueue.enqueue(
      {label: `Delete ${entries.length} items`, kind: 'delete', entryCount: entries.length},
      async () => {
        const {data} = await typedApi.deleteEntries(entries)
        const deleted = data.deleted?.length || 0
        const failed = data.failed?.length || 0
        if (deleted > 0) {
          setNotification({
            type: 'success',
            title: t('folders_browser.delete_selected_done', {count: deleted}),
          })
        }
        if (failed > 0) {
          setNotification({
            type: 'error',
            title: t('folders_browser.delete_selected_failed', {count: failed}),
            text: failedEntriesReason(data.failed, t),
          })
        }
        await loadBrowse()
      },
    )
    fsSelection.clearSelection()
    clearFocus()
  }
  dialogsStore.confirm.action = async () => {
    try {
      await deleteEntries()
    } catch (error) {
      const title = t('folders_browser.delete_selected_failed', {count: entries.length})
      setNotification({type: 'error', title, text: folderOperationErrorText(error, t, '')})
    }
  }
  dialogsStore.confirm.show = true
}

async function doFsOperation(
  operation: 'copy' | 'move',
  entriesOverride?: {path: string; name: string}[],
) {
  const entries = entriesOverride ?? fsSelection.selectedEntries.map((e) => ({
    path: e.path,
    name: e.name,
  }))
  if (!entries.length) return

  // Always use the built-in folder browser (same UX in Electron and LAN browser).
  folderPickerOperation.value = operation
  folderPickerEntries.value = entries
  folderPickerOpen.value = true
}

async function onFolderPickerConfirm(paths: string[]) {
  folderPickerOpen.value = false
  const destination = paths[0]
  if (!destination || !folderPickerEntries.value.length) return
  const operation = folderPickerOperation.value
  const entries = folderPickerEntries.value
  // Before the wait: the picker may be opened for other entries while this operation runs.
  folderPickerEntries.value = []
  try {
    await executeFsOperation(operation, entries, destination)
  } catch (error) {
    const title = t(operation === 'copy' ? 'notifications_text.entries_copy_failed' : 'notifications_text.entries_move_failed', {count: entries.length})
    setNotification({type: 'error', title, text: folderOperationErrorText(error, t, '')})
  }
}

async function executeFsOperation(
  operation: 'copy' | 'move',
  entries: {path: string; name: string}[],
  destination: string,
) {
  const selectionAtStart = fsSelection.selectedMap
  const opLabel = `${operation === 'copy' ? 'Copy' : 'Move'} ${entries.length} items to ${destination.split(/[/\\]/).pop() || destination}`
  const opKind = operation === 'copy' ? 'copy' as const : 'move' as const

  await fsQueue.enqueue(
    {label: opLabel, kind: opKind, entryCount: entries.length},
    async () => {
      if (operation === 'copy') {
        const {data} = await typedApi.copyEntries(entries, destination)
        const copied = data.copied?.length || 0
        const failed = data.failed?.length || 0
        if (copied > 0) {
          setNotification({type: 'success', title: t('notifications_text.entries_copied', {count: copied})})
        }
        if (failed > 0) {
          setNotification({type: 'error', title: t('notifications_text.entries_copy_failed', {count: failed}), text: failedEntriesReason(data.failed, t)})
        }
      } else {
        const {data} = await typedApi.moveEntries(entries, destination)
        const moved = data.moved?.length || 0
        const failed = data.failed?.length || 0
        if (moved > 0) {
          setNotification({type: 'success', title: t('notifications_text.entries_moved', {count: moved})})
        }
        if (failed > 0) {
          setNotification({type: 'error', title: t('notifications_text.entries_move_failed', {count: failed}), text: failedEntriesReason(data.failed, t)})
        }
      }
      await loadBrowse()
    },
  )
  clearSelectionSince(selectionAtStart)
}

/** A long operation must not drop what was selected while it ran. */
function clearSelectionSince(selectionAtStart: typeof fsSelection.selectedMap) {
  if (fsSelection.selectedMap === selectionAtStart) fsSelection.clearSelection()
}

function onCopySelectedTo(entries?: {path: string; name: string}[]) {
  void doFsOperation('copy', entries)
}

function onMoveSelectedTo(entries?: {path: string; name: string}[]) {
  void doFsOperation('move', entries)
}

function onMediaContextMenu(event: MouseEvent, item: MediaItem) {
  setFocus({kind: 'media', id: Number(item.id)})
  if (contextMenuRetargetsSelection(
    itemsStore.isSelect,
    itemsStore.selectedIds.has(Number(item.id)),
  )) {
    itemsStore.selectSingle(item)
    fsSelection.clearSelection()
  }
  const {getContextMenu} = useItemContextMenu(item, 'media', null, true, null)
  contextMenuStore.showContextMenu({
    content: getContextMenu() as ContextMenuEntry[],
    x: event.clientX,
    y: event.clientY,
    targetItemId: item.id,
    // List and icon rows have no grid card to lift: the media card grows out of the row.
    detailMedia: item,
    anchorRect: anchorRectFromEvent(event),
  })
}

async function openTagsForPath(folderPath: string) {
  contextTagsPath.value = folderPath
  await nextTick()
  contextTagsMenuOpen.value = true
  contextTagsActivator.value?.click()
}

async function deleteFolderWithConfirm(folderPath: string) {
  try {
    const filter = {
      id: null,
      active: true,
      lock: false,
      note: null,
      param: 'path',
      type: 'string',
      cond: 'under folder',
      val: folderPath,
    }

    const mediaTypesToCollect = mediaTypeId.value != null
      ? [mediaTypeId.value]
      : visibleMediaTypes.value.map((mt) => mt.id)

    // A failed query ends the operation: the confirmation must state the real number of files.
    const collected = new Set<number>()
    for (const mtId of mediaTypesToCollect) {
      const {data} = await typedApi.getMediaIds({mediaTypeId: mtId, filters: [filter]})
      for (const rawId of data.ids || []) {
        const id = Number(rawId)
        if (Number.isFinite(id) && id > 0) collected.add(id)
      }
    }
    const allIds = [...collected]
    if (!allIds.length) {
      setNotification({
        type: 'info',
        title: t('folders_browser.delete_folder_empty'),
      })
      return
    }

    const count = allIds.length
    dialogsStore.confirm.variant = 'delete'
    dialogsStore.confirm.checkBox = false
    dialogsStore.confirm.checkBox2 = false
    dialogsStore.confirm.checkBoxText = t('actions.delete_permanently')
    dialogsStore.confirm.checkBox2Text = t('actions.also_delete_files')
    dialogsStore.confirm.checkBox2RequiresPrimary = true
    dialogsStore.confirm.confirmText = t('common.delete_count', {count})
    // The confirmation renders inline HTML, and folder names may contain "<" or "&".
    const safePath = escapeHtml(folderPath)
    dialogsStore.confirm.text = t('folders_browser.delete_folder_confirm', {count, path: safePath})
    dialogsStore.confirm.permanentText = `${t('media.delete_permanently_confirm')}\n${safePath} (${count})`
    dialogsStore.confirm.warnOriginalDeletion = true
    dialogsStore.confirm.action = async () => {
      const permanent = Boolean(dialogsStore.confirm.checkBox)
      const withFile = Boolean(dialogsStore.confirm.checkBox2)
      await fsQueue.enqueue(
        {
          label: `Delete ${allIds.length} media from ${folderPath.split(/[/\\]/).pop() || folderPath}`,
          kind: 'delete',
          entryCount: allIds.length,
        },
        () => runBulkDeleteJob({
          ids: allIds,
          permanent,
          start: () => typedApi.startMediaDeleteJob({ids: allIds, with_file: withFile, permanent}),
          onSettled: () => loadBrowse(),
        }),
      )
    }
    dialogsStore.confirm.show = true
  } catch (error) {
    console.error('Failed to query folder media', error)
    setNotification({
      type: 'error',
      title: t('folders_browser.delete_folder_error'),
    })
  }
}

watch(
  () => JSON.stringify([searchQuery.value.trim(), tagFilterId.value, presenceFilter.value, showHidden.value]),
  () => {
    itemsStore.clearSelection()
    fsSelection.clearSelection()
    clearFocus()
  },
  {flush: 'sync'},
)

watch(
  () => [pathFromQuery.value, mediaTypeId.value, appStore.is_app_ready, presenceFilter.value] as const,
  () => {
    writeFoldersPageState({presenceFilter: presenceFilter.value})
    void loadBrowse()
  },
  {immediate: true},
)

watch(foldersViewMode, (value) => {
  writeFoldersPageState({viewMode: value, listMode: value === 'list'})
  if (value !== 'list') {
    itemsStore.view = 1
  }
})

watch(showFiltersPanel, (value) => {
  writeFoldersPageState({showFiltersPanel: value})
})

watch(showHidden, () => {
  if (currentPath.value) void loadBrowse()
})

watch(uniqueFolderTagChips, (chips) => {
  if (tagFilterId.value != null && !chips.some((chip) => chip.tagId === tagFilterId.value)) {
    tagFilterId.value = null
  }
})

watch(pathFromQuery, (path) => {
  recordFolderHistory(path)
}, {immediate: true})

watch(visibleMedia, (items) => {
  syncPlaylist(items)
})

let resizeObserver: ResizeObserver | null = null

onMounted(() => {
  eventBus.on('folders:go-up', goUp)
  eventBus.on('folders:history-back', goHistoryBack)
  eventBus.on('folders:history-forward', goHistoryForward)
  eventBus.on('folders:delete-selected', () => { void onDeleteSelected() })
  const restoredPath = resolveSavedPath(savedFoldersPageState)
  if (!pathFromQuery.value && restoredPath) {
    // Keep the library-roots entry from the immediate path watch so Back works.
    void router.replace({
      path: '/folders',
      query: {
        path: restoredPath,
        ...(mediaTypeId.value != null ? {mediaTypeId: String(mediaTypeId.value)} : {}),
      },
    })
  }
  eventBus.on('folders:open-path', navigateTo)
  eventBus.on('folders:open-tags', () => {
    if (currentPath.value) {
      currentTagsMenuOpen.value = true
      return
    }
    if (folders.value[0]) openTagsForPath(folders.value[0].path)
  })
  eventBus.on('folders:pending-add', (filePath: string) => {
    void ensurePendingAction(filePath, 'add')
  })
  eventBus.on('folders:pending-edit', (filePath: string) => {
    void ensurePendingAction(filePath, 'edit')
  })
  eventBus.on('folders:pending-play', (filePath: string) => {
    void ensurePendingAction(filePath, 'play')
  })
  if (clipboardEntriesContainerRef.value) {
    resizeObserver = new ResizeObserver(() => {
      recalcClipboardOverflow()
    })
    resizeObserver.observe(clipboardEntriesContainerRef.value)
  }
})

watch(clipboardEntriesContainerRef, (el) => {
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
  if (!el) return
  resizeObserver = new ResizeObserver(() => {
    recalcClipboardOverflow()
  })
  resizeObserver.observe(el)
  void nextTick().then(recalcClipboardOverflow)
})

watch(() => fsSelection.selectedEntries.length + itemsStore.selection.length, () => {
  void nextTick().then(recalcClipboardOverflow)
})

watch(() => itemsStore.isSelect, (enabled) => {
  if (!enabled) {
    fsSelection.clearSelection()
  }
})

watch(presenceFilter, () => {
  void nextTick().then(recalcClipboardOverflow)
})

type BrowserEntryRef =
  | {kind: 'folder'; name: string; path: string}
  | {kind: 'media'; name: string; id: number; path: string}
  | {kind: 'pending'; name: string; path: string; entry: FsBrowseEntry}

/** Same order as the grid (folders, library media, files not in the library). */
const browserEntries = computed<BrowserEntryRef[]>(() => [
  ...visibleFolders.value.map((f) => ({kind: 'folder' as const, name: f.name, path: f.path})),
  ...visibleMedia.value.map((m) => ({
    kind: 'media' as const,
    name: String(m.basename || (m.path ? String(m.path).split(/[/\\]/).pop() : '') || m.name || ''),
    id: Number(m.id),
    path: String(m.path || ''),
  })),
  ...fsFiles.value.map((entry) => ({kind: 'pending' as const, name: entry.name, path: entry.path, entry})),
])

function focusedBrowserIndex(): number {
  const f = browserFocus.value
  if (!f) return -1
  return browserEntries.value.findIndex((e) =>
    f.kind === 'media' ? e.kind === 'media' && e.id === Number(f.id) : e.kind === f.kind && 'path' in f && e.path === f.path)
}

function onBrowserKeyDown(event: KeyboardEvent) {
  if (event.defaultPrevented || !appStore.localhost) return
  if (playerStore.active || contextMenuStore.show || isBlockingOverlayOpen() || isTypingTarget(event.target)) return

  const index = focusedBrowserIndex()
  const current = index >= 0 ? browserEntries.value[index] : null
  const action = resolveFoldersPageKey({
    code: event.code,
    metaKey: event.metaKey,
    ctrlKey: event.ctrlKey,
    altKey: event.altKey,
    shiftKey: event.shiftKey,
    canCreate: Boolean(currentPath.value && fsRootPath.value) && !isRemoteBrowse.value,
    canEditEntries: !itemsStore.isSelect && !isRemoteBrowse.value,
    focusedKind: current?.kind ?? null,
    hasSelection: fsSelection.selectedEntries.length > 0,
  })
  if (!action) return
  event.preventDefault()
  event.stopImmediatePropagation()

  if (action === 'new-folder') openCreateFolderDialog()
  else if (action === 'new-file') openCreateFileDialog()
  else if (action === 'rename' && current) openRenameDialog({path: current.path, name: current.name})
  else if (action === 'delete-selected') void onDeleteSelected()
  else if (action === 'delete-folder' && current) void deleteFolderWithConfirm(current.path)
  else if (action === 'delete-pending' && current) void onDeleteSelected([{path: current.path, name: current.name}])
}

onMounted(() => {
  // Capture phase so these shortcuts win over the app-wide hotkeys.
  window.addEventListener('keydown', onBrowserKeyDown, true)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onBrowserKeyDown, true)
  eventBus.clearAll()
  clearFocus()
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
})
</script>

<style scoped>
.folders-page :deep(.folders-control-deck .items-control-deck__surface--card) {
  background:
    radial-gradient(120% 80% at 0% -20%, rgba(var(--v-theme-primary), 0.1), transparent 46%),
    rgb(var(--v-theme-surface));
}

.folders-page__explorer {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px var(--deck-pad-x, 14px) 10px;
  border-top: 1px solid rgba(var(--v-theme-primary), 0.1);
  background: rgba(var(--v-theme-primary), 0.035);
}

.folders-page__nav {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.folders-page__nav-cluster {
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  padding: 2px;
  border-radius: 12px;
  background: rgba(var(--v-theme-surface), 0.92);
  border: 1px solid rgba(var(--v-theme-primary), 0.14);
  box-shadow: 0 1px 0 rgba(var(--v-theme-on-surface), 0.04);
}

.folders-page__nav-btn {
  appearance: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 28px;
  margin: 0;
  padding: 0;
  border: 0;
  border-radius: 9px;
  background: transparent;
  color: rgb(var(--v-theme-primary));
  cursor: pointer;
  transition: background-color 140ms ease, color 140ms ease;
}

.folders-page__nav-btn + .folders-page__nav-btn {
  margin-inline-start: 1px;
}

.folders-page__nav-btn .v-icon {
  color: inherit;
  opacity: 1;
}

.folders-page__nav-btn:hover:not(:disabled) {
  background: rgba(var(--v-theme-primary), 0.1);
}

.folders-page__nav-btn:focus-visible {
  outline: 2px solid rgba(var(--v-theme-primary), 0.45);
  outline-offset: -2px;
}

.folders-page__nav-btn:disabled {
  color: rgba(var(--v-theme-on-surface), 0.32);
  opacity: 1;
  cursor: default;
  pointer-events: none;
}

.folders-page__nav-btn--on {
  background: rgba(var(--v-theme-primary), 0.12);
}

.folders-page__nav-divider {
  width: 1px;
  height: 16px;
  margin: 0 2px;
  background: rgba(var(--v-theme-primary), 0.16);
  flex-shrink: 0;
}

.folders-page__path {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: thin;
  padding: 2px;
}

.folders-page__path-sep {
  flex-shrink: 0;
  color: rgba(var(--v-theme-on-surface), 0.32);
}

.folders-page__path-seg {
  appearance: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
  max-width: 220px;
  height: 28px;
  margin: 0;
  padding: 0 10px;
  border: 0;
  border-radius: 999px;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 0.75rem;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
  transition: background-color 140ms ease, color 140ms ease;
}

.folders-page__path-seg:hover:not(:disabled) {
  background: rgba(var(--v-theme-primary), 0.08);
  color: rgb(var(--v-theme-primary));
}

.folders-page__path-seg:focus-visible {
  outline: 2px solid rgba(var(--v-theme-primary), 0.45);
  outline-offset: 0;
}

.folders-page__path-seg:disabled {
  opacity: 0.55;
  cursor: default;
}

.folders-page__path-seg--current {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__path-seg--current:hover:not(:disabled) {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__path-seg--ellipsis {
  min-width: 28px;
  justify-content: center;
  letter-spacing: 0.08em;
}

.folders-page__current-tags {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
  max-width: 28%;
  overflow-x: auto;
  scrollbar-width: none;
}

.folders-page__tag-pill {
  display: inline-flex;
  align-items: center;
  max-width: 96px;
  height: 20px;
  padding: 0 8px;
  border-radius: 999px;
  background: rgba(var(--v-theme-primary), 0.16);
  color: inherit;
  font-size: 0.65rem;
  font-weight: 600;
  line-height: 1;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.folders-page__toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 10px var(--deck-pad-x, 14px);
  border-top: 1px solid rgba(var(--v-theme-primary), 0.12);
  background: rgba(var(--v-theme-primary), 0.035);
}

.folders-page__search {
  min-width: 80px;
  max-width: 200px;
  flex: 1 1 100px;
}

.folders-page__search :deep(.v-field) {
  --v-input-control-height: 36px;
}

.folders-page__search :deep(.v-field__outline) {
  --v-field-border-opacity: 0.18;
}

.folders-page__search :deep(.v-field) {
  background: rgba(var(--v-theme-on-surface), 0.03);
}

.folders-page__search :deep(.v-field__input) {
  min-height: 36px !important;
  max-height: 36px;
  padding-top: 0 !important;
  padding-bottom: 0 !important;
  padding-inline: 10px 6px !important;
  align-items: center;
  font-size: 0.75rem !important;
  line-height: 1.2 !important;
}

.folders-page__search :deep(.v-field__prepend-inner) {
  padding-top: 0;
  align-self: center;
}

.folders-page__search :deep(.v-field__prepend-inner .v-icon) {
  font-size: 16px !important;
}

.folders-page__filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  flex: 1 1 220px;
  min-width: 0;
}

.folders-page__chip-rail {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  scrollbar-width: thin;
}

.folders-page__filter-chip {
  appearance: none;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
  height: 28px;
  margin: 0;
  padding: 0 10px;
  border: 1px solid rgba(var(--v-theme-primary), 0.12);
  border-radius: 999px;
  background: rgba(var(--v-theme-surface), 0.8);
  color: rgba(var(--v-theme-on-surface), 0.72);
  font: inherit;
  font-size: 0.72rem;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
}

.folders-page__filter-chip:hover {
  border-color: rgba(var(--v-theme-primary), 0.28);
  color: rgb(var(--v-theme-primary));
}

.folders-page__filter-chip--on {
  background: var(--chip-accent, rgb(var(--v-theme-primary)));
  border-color: transparent;
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__filter-chip--on:hover {
  background: var(--chip-accent, rgb(var(--v-theme-primary)));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__actions {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
  flex-shrink: 0;
}

.folders-page__cta-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 18px;
  height: 18px;
  margin-left: 6px;
  padding: 0 5px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.22);
  font-size: 0.65rem;
  font-weight: 700;
  line-height: 1;
}

.folders-page__progress {
  margin: 0;
}

.folders-page__skeleton {
  padding-top: 4px;
}

.folders-page__appearance-section {
  border-top: 1px solid rgba(var(--v-theme-primary), 0.12);
}

.folders-page__size-slider {
  width: 222px;
  flex: 0 0 auto;
}

.folders-page__appearance-deck {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 12px 14px;
  padding: 10px 14px;
  background: rgba(var(--v-theme-primary), 0.03);
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-group) {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  min-width: 0;
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-group + .toolbar-appearance__deck-group) {
  padding-left: 14px;
  border-left: 1px solid rgba(var(--v-theme-primary), 0.12);
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-label) {
  font-size: 0.6875rem;
  font-weight: 400;
  letter-spacing: normal;
  text-transform: none;
  opacity: 0.55;
  padding-inline: 6px;
  line-height: 1.2;
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-track),
.folders-page__appearance-deck :deep(.items-view-track) {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border-radius: 999px;
  background: rgba(var(--v-theme-surface), 0.9);
  border: 1px solid rgba(var(--v-theme-primary), 0.12);
}

.folders-page__appearance-deck :deep(.items-view-track--icons .items-view-opt) {
  padding: 0;
  width: 26px;
  min-width: 26px;
  justify-content: center;
  gap: 0;
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-opt),
.folders-page__appearance-deck :deep(.items-view-opt) {
  appearance: none;
  border: 0;
  margin: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 28px;
  height: 26px;
  padding: 0 10px;
  border-radius: 999px;
  background: transparent;
  color: rgba(var(--v-theme-primary), 0.72);
  font: inherit;
  font-size: 0.75rem;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease;
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-opt:hover),
.folders-page__appearance-deck :deep(.items-view-opt:hover) {
  background: rgba(var(--v-theme-primary), 0.08);
  color: rgb(var(--v-theme-primary));
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-opt--active),
.folders-page__appearance-deck :deep(.items-view-opt--active) {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__appearance-deck :deep(.toolbar-appearance__deck-opt--active:hover),
.folders-page__appearance-deck :deep(.items-view-opt--active:hover) {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  padding: 56px 16px 48px;
  text-align: center;
}

.folders-page__empty-orb {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 88px;
  height: 88px;
  color: rgb(var(--v-theme-primary));
}

.folders-page__empty-glow {
  position: absolute;
  inset: 8px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(var(--v-theme-primary), 0.28), transparent 70%);
  filter: blur(2px);
  pointer-events: none;
}

.folders-page__empty-art {
  flex: 0 0 auto;
  max-width: 100%;
  pointer-events: none;
}

.folders-page__empty-copy {
  max-width: 36rem;
  margin: 0;
  color: rgba(var(--v-theme-on-surface), 0.62);
  font-size: 0.9rem;
  line-height: 1.45;
}

.folders-page__hidden-activator {
  position: absolute;
  width: 1px;
  height: 1px;
  opacity: 0;
  pointer-events: none;
}

.folders-page__mode-track {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border-radius: 999px;
  background: rgba(var(--v-theme-surface), 0.9);
  border: 1px solid rgba(var(--v-theme-primary), 0.12);
}

.folders-page__mode-opt {
  appearance: none;
  border: 0;
  margin: 0;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 28px;
  height: 28px;
  padding: 0 10px;
  border-radius: 999px;
  background: transparent;
  color: rgba(var(--v-theme-primary), 0.72);
  font: inherit;
  font-size: 0.75rem;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease;
}

.folders-page__mode-opt:hover {
  background: rgba(var(--v-theme-primary), 0.08);
  color: rgb(var(--v-theme-primary));
}

.folders-page__mode-opt--active {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__mode-opt--active:hover {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.folders-page__mode-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 16px;
  height: 16px;
  padding: 0 4px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-primary), 0.22);
  font-size: 0.625rem;
  font-weight: 700;
  line-height: 1;
}

.folders-page__mode-opt:not(.folders-page__mode-opt--active) .folders-page__mode-badge {
  background: rgba(var(--v-theme-primary), 0.16);
  color: rgb(var(--v-theme-primary));
}

.folders-page__clipboard-entry {
  flex-shrink: 0;
  max-width: 160px;
  overflow: hidden;
}

.folders-page__clipboard-entry :deep(.v-chip__content) {
  min-width: 0;
  overflow: hidden;
}

.folders-page__clipboard-entry-name {
  display: block;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.folders-page__clipboard-entry.chip-bar-entry--overflow-hidden {
  display: none !important;
}

.folders-page__clipboard-entry--more {
  flex-shrink: 0;
  min-width: 2.25rem;
  justify-content: center;
  font-weight: 600;
}

.folders-page__clipboard-entry--more-hidden {
  display: none !important;
}

.folders-page__clipboard-entry--more.chip-bar-entry--more-measure {
  display: inline-flex !important;
  position: absolute;
  visibility: hidden;
  pointer-events: none;
}

.folders-page__queue-bar {
  display: flex;
  align-items: center;
  padding: 2px 0 8px;
  color: rgba(var(--v-theme-on-surface), 0.5);
  font-size: 0.65rem;
  line-height: 1;
}

.folders-page__queue-text {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

@media (max-width: 959px) {
  .folders-page__mode-opt span:not(.folders-page__mode-badge) {
    display: none;
  }

  .folders-page__mode-opt {
    padding: 0 8px;
  }

  .folders-page__current-tags {
    display: none;
  }

  /* Media-type chips: icon only; "All" keeps its label (no span). */
  .folders-page__chip-rail:not(.folders-page__chip-rail--tags) .folders-page__filter-chip > span {
    display: none;
  }

  .folders-page__chip-rail:not(.folders-page__chip-rail--tags) .folders-page__filter-chip:has(> .v-icon) {
    padding: 0 8px;
  }
}

/* Phone only: search on its own row; filter chips fill the rest. */
@media (max-width: 599px) {
  .folders-page__search {
    max-width: none;
    flex: 1 1 100%;
  }

  .folders-page__filters {
    flex: 1 1 0;
    min-width: 0;
  }

  .folders-page__nav {
    flex-wrap: wrap;
    row-gap: 8px;
  }

  .folders-page__actions {
    margin-left: auto;
    flex-shrink: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .folders-page__nav-btn,
  .folders-page__path-seg,
  .folders-page__filter-chip,
  .folders-page__mode-opt {
    transition: none;
  }
}
</style>

<style>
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

.folders-page__more-menu {
  min-width: 0 !important;
}

.folders-page__more-menu .v-list {
  padding: 4px !important;
}

.folders-page__more-menu .v-list-item {
  min-height: 32px !important;
  padding-top: 0 !important;
  padding-bottom: 0 !important;
  padding-inline: 8px 10px !important;
}

.folders-page__more-menu .v-list-item__prepend {
  margin-inline-end: 8px !important;
}

.folders-page__more-menu .v-list-item__prepend > .v-icon {
  font-size: 16px !important;
}

.folders-page__more-menu .v-list-item__prepend .v-list-item__spacer {
  width: 8px !important;
}

.folders-page__more-menu .v-list-item-title {
  font-size: 0.75rem !important;
  line-height: 1.2 !important;
}

.folders-page__error-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}

.folders-page__places-menu .v-list {
  max-height: min(360px, 50vh);
  overflow-y: auto;
}
</style>

