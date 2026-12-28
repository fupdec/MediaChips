<template>
  <div
    class="media-folder-browser"
    :class="{
      'media-folder-browser--fill': fillHeight,
      'media-folder-browser--entry-actions': Boolean($slots.entryActions),
      'media-folder-browser--chooser': chooserMode,
    }"
  >
    <div
      v-if="inlinePlaces && places.length"
      class="media-folder-browser__places-bar"
      role="toolbar"
      :aria-label="t('media.adding.browser_places')"
    >
      <button
        v-for="place in places"
        :key="place.id"
        type="button"
        class="media-folder-browser__place-chip"
        :class="{'media-folder-browser__place-chip--active': activePlaceId === place.id}"
        :disabled="loading || disabled"
        :title="formatDisplayPath(place.path)"
        @click="emit('selectPlace', place.path)"
      >
        <v-icon size="16" :icon="place.icon || 'mdi-folder'"/>
        <span>{{ placeLabel(place) }}</span>
      </button>
    </div>

    <div class="media-folder-browser__panel">
      <div class="media-folder-browser__toolbar">
        <div class="media-folder-browser__nav">
          <div class="media-folder-browser__nav-cluster">
            <button
              type="button"
              class="media-folder-browser__nav-btn"
              :disabled="loading || disabled || !canGoBack"
              :aria-label="t('folders_browser.back')"
              @click="goHistoryBack"
            >
              <v-icon size="16" icon="mdi-arrow-left"/>
            </button>
            <button
              type="button"
              class="media-folder-browser__nav-btn"
              :disabled="loading || disabled || !canGoForward"
              :aria-label="t('folders_browser.forward')"
              @click="goHistoryForward"
            >
              <v-icon size="16" icon="mdi-arrow-right"/>
            </button>
            <button
              type="button"
              class="media-folder-browser__nav-btn"
              :disabled="loading || disabled || !canGoUp"
              :aria-label="t('media.adding.browser_up')"
              @click="goUp"
            >
              <v-icon size="16" icon="mdi-arrow-up"/>
            </button>
            <template v-if="places.length && !inlinePlaces">
              <span
                class="media-folder-browser__nav-divider"
                aria-hidden="true"
              />
              <v-menu
                :disabled="loading || disabled"
                location="bottom start"
                content-class="media-folder-browser__places-menu"
              >
                <template #activator="{props: menuProps}">
                  <button
                    v-bind="menuProps"
                    type="button"
                    class="media-folder-browser__nav-btn"
                    :class="{'media-folder-browser__nav-btn--on': Boolean(activePlaceId)}"
                    :aria-label="t('media.adding.browser_places')"
                    v-tooltip:top="t('media.adding.browser_places')"
                  >
                    <v-icon size="16" icon="mdi-dots-horizontal"/>
                  </button>
                </template>
                <v-list density="compact">
                  <v-list-item
                    v-for="place in places"
                    :key="place.id"
                    :prepend-icon="place.icon || 'mdi-folder'"
                    :title="placeLabel(place)"
                    :active="activePlaceId === place.id"
                    slim
                    :disabled="loading || disabled"
                    @click="emit('selectPlace', place.path)"
                  />
                </v-list>
              </v-menu>
            </template>
            <button
              type="button"
              class="media-folder-browser__nav-btn"
              :disabled="loading || disabled"
              :aria-label="t('folders_browser.refresh')"
              @click="refresh"
            >
              <v-icon size="16" icon="mdi-refresh"/>
            </button>
          </div>

          <form
            v-if="editingPath"
            class="media-folder-browser__path-editor"
            @submit.prevent="submitPath"
          >
            <input
              ref="pathInput"
              class="media-folder-browser__path-input"
              :aria-label="t('media.adding.browser_edit_path')"
              :disabled="loading || disabled"
              autocomplete="off"
              spellcheck="false"
              @keydown.esc.stop.prevent="editingPath = false"
              @blur="editingPath = false"
            />
          </form>
          <nav
            v-else
            class="media-folder-browser__path"
            :aria-label="t('navigation.folders')"
          >
            <template
              v-for="(item, index) in breadcrumbItems"
              :key="item.path"
            >
              <v-icon
                v-if="index > 0"
                icon="mdi-chevron-right"
                size="14"
                class="media-folder-browser__path-sep"
              />
              <button
                type="button"
                class="media-folder-browser__path-seg"
                :class="{'media-folder-browser__path-seg--current': index === breadcrumbItems.length - 1}"
                :disabled="loading || disabled"
                :title="formatDisplayPath(item.path)"
                @click="navigateTo(item.path)"
              >
                <span class="media-folder-browser__path-seg-label">{{ item.title }}</span>
              </button>
            </template>
          </nav>
          <button
            type="button"
            class="media-folder-browser__nav-btn media-folder-browser__edit-path"
            :disabled="loading || disabled"
            :aria-label="t('media.adding.browser_edit_path')"
            v-tooltip:top="t('media.adding.browser_edit_path')"
            @click="startPathEditing"
          >
            <v-icon size="16" icon="mdi-pencil-outline"/>
          </button>
        </div>

        <div
          v-if="showFolderTagActions"
          class="media-folder-browser__actions"
        >
          <FolderTagsMenu
            :folder-path="currentPath"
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
                :disabled="loading || disabled || !currentPath"
                v-tooltip:top="t('media.adding.folder_tags_edit')"
              >
                <v-icon size="18" icon="mdi-tag-multiple-outline"/>
              </v-btn>
            </template>
          </FolderTagsMenu>
          <v-btn
            :aria-label="t('media.adding.folder_tags_manager_open')"
            size="small"
            variant="tonal"
            color="primary"
            rounded="xl"
            icon
            v-tooltip:top="t('media.adding.folder_tags_manager_open')"
            @click="folderTagsManagerOpen = true"
          >
            <v-icon size="18" icon="mdi-folder-multiple-outline"/>
          </v-btn>
        </div>

        <div v-if="showFavoriteActions" class="media-folder-browser__actions">
          <v-btn size="small" variant="tonal" color="primary" rounded="xl" icon
                 :disabled="loading || disabled || !currentPath || !!error || (!isFavorite && favorites.length >= 100)"
                 :aria-label="t(isFavorite ? 'sources.remove_favorite' : 'sources.add_favorite')" :aria-pressed="isFavorite"
                 v-tooltip:top="t(isFavorite ? 'sources.remove_favorite' : 'sources.add_favorite')" @click="toggleFavorite">
            <v-icon size="18" :icon="isFavorite ? 'mdi-star' : 'mdi-star-outline'" />
          </v-btn>
          <v-menu v-if="favorites.length" location="bottom end" :offset="8"
                  max-width="min(360px, calc(100vw - 32px))" max-height="320"
                  content-class="media-folder-browser__places-menu media-folder-browser__favorites-menu">
            <template #activator="{props: menuProps}">
              <v-btn v-bind="menuProps" size="small" variant="tonal" color="primary" rounded="xl" icon
                     :disabled="loading || disabled" :aria-label="t('sources.open_favorites')"
                     v-tooltip:top="t('sources.open_favorites')">
                <v-badge :content="favorites.length" color="primary" floating>
                  <v-icon size="18" icon="mdi-bookmark-multiple-outline" />
                </v-badge>
              </v-btn>
            </template>
            <v-list density="compact" :aria-label="t('sources.favorites')">
              <v-list-item v-for="favorite in favorites" :key="favorite.path"
                           :title="favorite.title.replace(/^\/ \/ /, '/ ')" :active="favorite.path === currentPath"
                           prepend-icon="mdi-folder-outline" @click="openFavorite(favorite)">
                <template #append>
                  <v-btn icon size="x-small" variant="text" :aria-label="t('sources.remove_favorite')"
                         @click.stop="removeFavorite(favorite.path)">
                    <v-icon size="16" icon="mdi-close" />
                    <v-tooltip activator="parent" location="top" class="media-folder-browser__favorite-tooltip"
                               :text="t('sources.remove_favorite')" />
                  </v-btn>
                </template>
              </v-list-item>
            </v-list>
          </v-menu>
        </div>

        <div v-if="showOperateActions" class="media-folder-browser__actions">
          <v-btn
            size="small" variant="tonal" color="primary" rounded="xl" icon
            :disabled="loading || disabled || !currentPath"
            :aria-label="t('folders_browser.new_folder')"
            v-tooltip:top="`${t('folders_browser.new_folder')} (${modKey}+Shift+N)`"
            @click="openNameDialog('folder')"
          >
            <v-icon size="18" icon="mdi-folder-plus-outline"/>
          </v-btn>
          <v-btn
            v-if="!foldersOnly"
            size="small" variant="tonal" color="primary" rounded="xl" icon
            :disabled="loading || disabled || !currentPath"
            :aria-label="t('folders_browser.new_file')"
            v-tooltip:top="`${t('folders_browser.new_file')} (${modKey}+Alt+N)`"
            @click="openNameDialog('file')"
          >
            <v-icon size="18" icon="mdi-file-plus-outline"/>
          </v-btn>
        </div>

        <v-menu
          v-if="showViewOptions"
          :disabled="disabled"
          location="bottom end"
          :close-on-content-click="false"
          content-class="media-folder-browser__places-menu media-folder-browser__view-menu"
        >
          <template #activator="{props: menuProps}">
            <v-btn
              :aria-label="t('media.adding.browser_view_options')"
              v-bind="menuProps"
              size="small"
              variant="tonal"
              color="primary"
              rounded="xl"
              icon
              :class="{'media-folder-browser__view-btn--on': displayOptionsActive}"
              v-tooltip:top="t('media.adding.browser_view_options')"
            >
              <v-icon size="18" icon="mdi-eye-outline"/>
            </v-btn>
          </template>
          <v-list density="compact">
            <v-list-item
              v-if="!foldersOnly && !isFilePicker"
              slim
              @click="hideInLibrary = !hideInLibrary"
            >
              <template #prepend>
                <v-checkbox-btn
                  v-model="hideInLibrary"
                  density="compact"
                  @click.stop
                />
              </template>
              <v-list-item-title>
                {{ t('media.adding.browser_hide_in_library') }}
              </v-list-item-title>
            </v-list-item>
            <v-list-item
              v-if="!foldersOnly && !isFilePicker"
              slim
              @click="hideNonMedia = !hideNonMedia"
            >
              <template #prepend>
                <v-checkbox-btn
                  v-model="hideNonMedia"
                  density="compact"
                  @click.stop
                />
              </template>
              <v-list-item-title>
                {{ t('media.adding.browser_hide_non_media') }}
              </v-list-item-title>
            </v-list-item>
            <v-list-item
              slim
              @click="showHidden = !showHidden"
            >
              <template #prepend>
                <v-checkbox-btn
                  v-model="showHidden"
                  density="compact"
                  @click.stop
                />
              </template>
              <v-list-item-title>
                {{ t('media.adding.browser_show_hidden') }}
              </v-list-item-title>
            </v-list-item>
          </v-list>
        </v-menu>
      </div>

      <v-alert
        v-if="error"
        type="error"
        variant="tonal"
        density="compact"
        rounded="lg"
        class="ma-2 text-caption"
      >
        {{ error }}
      </v-alert>

      <v-alert
        v-if="truncated"
        type="warning"
        variant="tonal"
        density="compact"
        rounded="lg"
        class="ma-2 text-caption"
      >
        {{ t('media.adding.browser_truncated') }}
      </v-alert>

      <div
        ref="listEl"
        class="media-folder-browser__list"
        tabindex="0"
        @keydown.capture="onListKeydown"
      >
        <div
          v-if="!loading && !visibleEntries.length"
          class="media-folder-browser__empty"
        >
          {{ emptyText || t('media.adding.browser_empty') }}
        </div>
        <template v-else>
          <div
            class="media-folder-browser__header"
            :class="{'media-folder-browser__header--selectable': showSelection}"
          >
            <button
              type="button"
              :disabled="loading"
              class="media-folder-browser__col media-folder-browser__col--name media-folder-browser__sort"
              :class="{'media-folder-browser__sort--active': sortKey === 'name'}"
              @click="toggleSort('name')"
            >
              <span>{{ t('media.adding.browser_col_name') }}</span>
              <v-icon
                v-if="sortKey === 'name'"
                :icon="sortDesc ? 'mdi-menu-down' : 'mdi-menu-up'"
                size="14"
              />
            </button>
            <button
              type="button"
              v-if="!hideFileDetails"
              :disabled="loading"
              class="media-folder-browser__col media-folder-browser__col--size media-folder-browser__sort"
              :class="{'media-folder-browser__sort--active': sortKey === 'size'}"
              @click="toggleSort('size')"
            >
              <span>{{ t('media.adding.browser_col_size') }}</span>
              <v-icon
                v-if="sortKey === 'size'"
                :icon="sortDesc ? 'mdi-menu-down' : 'mdi-menu-up'"
                size="14"
              />
            </button>
            <button
              type="button"
              v-if="!hideFileDetails"
              :disabled="loading"
              class="media-folder-browser__col media-folder-browser__col--mtime media-folder-browser__sort"
              :class="{'media-folder-browser__sort--active': sortKey === 'mtime'}"
              @click="toggleSort('mtime')"
            >
              <span>{{ t('media.adding.browser_col_modified') }}</span>
              <v-icon
                v-if="sortKey === 'mtime'"
                :icon="sortDesc ? 'mdi-menu-down' : 'mdi-menu-up'"
                size="14"
              />
            </button>
            <span
              v-if="!foldersOnly && !isFilePicker"
              class="media-folder-browser__col media-folder-browser__col--status"
            />
          </div>
          <v-list
            v-if="loading"
            class="py-0 media-folder-browser__skeleton"
            role="status"
            aria-busy="true"
            :aria-label="t('common.loading')"
          >
            <v-list-item
              v-for="(row, index) in skeletonRows"
              :key="index"
              rounded="0"
              aria-hidden="true"
            >
              <template #prepend>
                <span v-if="showSelection" class="media-folder-browser__skeleton-check media-folder-browser__check">
                  <span class="media-folder-browser__bone media-folder-browser__bone--check"/>
                </span>
                <v-icon
                  :icon="row.isDirectory ? 'mdi-folder' : 'mdi-file-outline'"
                  class="media-folder-browser__icon media-folder-browser__skeleton-icon"
                />
              </template>
              <div class="media-folder-browser__row-body">
                <span class="media-folder-browser__col media-folder-browser__col--name">
                  <span class="media-folder-browser__bone" :style="{width: `${row.nameWidth}px`, maxWidth: `${row.namePercent}%`}"/>
                </span>
                <span v-if="!hideFileDetails" class="media-folder-browser__col media-folder-browser__col--size">
                  <span class="media-folder-browser__bone" :class="{'media-folder-browser__bone--dash': row.isDirectory}"
                    :style="{width: row.isDirectory ? '8px' : `${row.sizeWidth}px`}"/>
                </span>
                <span v-if="!hideFileDetails" class="media-folder-browser__col media-folder-browser__col--mtime">
                  <span class="media-folder-browser__bone media-folder-browser__bone--date"/>
                </span>
                <span v-if="!foldersOnly && !isFilePicker" class="media-folder-browser__col media-folder-browser__col--status">
                  <span v-if="!row.isDirectory" class="media-folder-browser__bone media-folder-browser__bone--badge"/>
                </span>
              </div>
              <template v-if="$slots.entryActions" #append>
                <div class="media-folder-browser__entry-actions">
                  <span v-if="!row.isDirectory" class="media-folder-browser__bone media-folder-browser__bone--action"/>
                </div>
              </template>
            </v-list-item>
          </v-list>
          <v-list
            v-else
            density="compact"
            class="py-0"
          >
            <v-list-item
              v-for="entry in visibleEntries"
              :key="entry.path"
              :active="selectedPaths.has(entry.path)"
              :disabled="disabled || (entry.inLibrary && !entry.isDirectory && !isFilePicker && !$slots.entryActions)"
              :data-entry-path="entry.path"
              :class="{'media-folder-browser__row--cursor': cursorPath === entry.path}"
              rounded="0"
              @click="onEntryActivate(entry)"
              @contextmenu="onEntryContextMenu($event, entry)"
            >
              <template #prepend>
                <v-checkbox
                  v-if="showSelection"
                  :model-value="selectedPaths.has(entry.path)"
                  :disabled="disabled || (selectAddableOnly && !entry.isDirectory && !entry.addable) || (entry.inLibrary && !entry.isDirectory && !isFilePicker) || (isFilePicker && entry.isDirectory)"
                  density="compact"
                  hide-details
                  class="mt-0 media-folder-browser__check"
                  @click.stop
                  @update:model-value="(checked) => toggleEntry(entry, Boolean(checked))"
                />
                <v-icon
                  :icon="entry.isDirectory ? 'mdi-folder' : 'mdi-file-outline'"
                  :color="entry.isDirectory ? folderIconColor : undefined"
                  :style="entry.isDirectory ? folderIconStyle : undefined"
                  class="media-folder-browser__icon"
                />
              </template>

              <div class="media-folder-browser__row-body">
                <span
                  class="media-folder-browser__col media-folder-browser__col--name text-truncate"
                  :title="entry.name"
                >
                  {{ entry.name }}
                  <span
                    v-if="enableFolderTags && entry.isDirectory && folderTagChips(entry.path).length"
                    class="media-folder-browser__tag-chips"
                  >
                    <v-chip
                      v-for="chip in folderTagChips(entry.path)"
                      :key="`${entry.path}:${chip.tagId}`"
                      size="x-small"
                      label
                      :color="chip.color || undefined"
                      variant="tonal"
                      class="ml-1"
                    >
                      {{ chip.name }}
                    </v-chip>
                  </span>
                </span>
                <span v-if="!hideFileDetails" class="media-folder-browser__col media-folder-browser__col--size text-medium-emphasis">
                  {{ formatEntrySize(entry) }}
                </span>
                <span v-if="!hideFileDetails" class="media-folder-browser__col media-folder-browser__col--mtime text-medium-emphasis">
                  {{ formatEntryMtime(entry) }}
                </span>
                <span
                  v-if="!foldersOnly && !isFilePicker"
                  class="media-folder-browser__col media-folder-browser__col--status"
                >
                  <v-chip
                    v-if="entry.inLibrary"
                    size="x-small"
                    color="secondary"
                    variant="tonal"
                    label
                  >
                    {{ t('media.adding.browser_in_library') }}
                  </v-chip>
                  <v-chip
                    v-else-if="entry.addable"
                    size="x-small"
                    color="success"
                    variant="tonal"
                    label
                  >
                    {{ t('media.adding.browser_addable') }}
                  </v-chip>
                  <v-chip
                    v-else-if="!entry.isDirectory"
                    size="x-small"
                    variant="outlined"
                    label
                  >
                    {{ t('media.adding.browser_not_media') }}
                  </v-chip>
                </span>
              </div>
              <template v-if="$slots.entryActions" #append>
                <div class="media-folder-browser__entry-actions">
                  <slot name="entryActions" :entry="entry" :loading="loading"/>
                </div>
              </template>
            </v-list-item>
          </v-list>
        </template>
      </div>
      <MediaSelectedPaths v-if="showSelectedPaths && selectedPaths.size" :paths="props.selectedPaths" :titles="pathTitles"
                          :disabled="disabled || loading"
                          @remove="path => emitSelection(new Set(props.selectedPaths.filter(selected => selected !== path)))" />
      <div v-if="showSelection || $slots.footerActions || $slots.importSettings" class="media-folder-browser__selection-bar"
           :class="{'media-folder-browser__selection-bar--with-extra': $slots.footerActions}">
        <span v-if="showSelection" class="media-folder-browser__selected-count" aria-live="polite">
          {{ t('media.adding.browser_selected_count', {count: selectedPaths.size}) }}
        </span>
        <div v-if="showSelection || $slots.footerActions || $slots.importSettings" class="media-folder-browser__selection-actions">
          <div v-if="$slots.footerActions || $slots.importSettings" class="media-folder-browser__selection-settings">
            <slot name="footerActions"/>
            <slot name="importSettings" />
          </div>
          <div v-if="showSelection" class="media-folder-browser__selection-controls">
            <v-divider v-if="$slots.footerActions || $slots.importSettings" vertical inset
                       class="media-folder-browser__selection-divider mx-2" />
            <v-btn v-if="!isFilePicker" size="small" variant="text" rounded="lg" icon
                   :disabled="loading || disabled || !currentPath"
                   :aria-label="t('media.adding.browser_select_folder')"
                   v-tooltip:top="t('media.adding.browser_select_folder')" @click="selectCurrentFolder">
              <v-icon size="18" icon="mdi-folder-check-outline"/>
            </v-btn>
            <v-btn v-if="!isFilePicker" size="small" variant="text" rounded="lg" icon
                   :disabled="loading || disabled || !selectableEntries.length || allVisibleSelected"
                   :aria-label="t('media.adding.browser_select_all')"
                   v-tooltip:top="t('media.adding.browser_select_all')" @click="selectAll">
              <v-icon size="18" icon="mdi-select-all"/>
            </v-btn>
            <v-btn size="small" variant="text" rounded="lg" icon
                   :disabled="loading || disabled || !selectedPaths.size"
                   :aria-label="t('media.adding.browser_clear_selection')"
                   v-tooltip:top="t('media.adding.browser_clear_selection')" @click="clearSelection">
              <v-icon size="18" icon="mdi-select-off"/>
            </v-btn>
            <v-btn size="small" variant="text" rounded="lg" icon
                   :disabled="loading || disabled"
                   :aria-label="t('media.adding.browser_edit_selection')"
                   aria-haspopup="dialog"
                   v-tooltip:top="t('media.adding.browser_edit_selection')" @click="editSelection">
              <v-badge :model-value="selectedPaths.size > 0" color="primary" dot floating aria-hidden="true">
                <v-icon size="18" icon="mdi-playlist-edit"/>
              </v-badge>
            </v-btn>
          </div>
        </div>
      </div>
    </div>

    <DialogSelectedPaths v-if="showSelection" v-model="selectionEditorOpen"
                         :selected-paths="props.selectedPaths" :disabled="loading || disabled"
                         :file-picker="isFilePicker" :hint="selectionHint"
                         @update:selected-paths="emitSelection(new Set($event))" />

    <DialogFolderTagsManager
      v-if="enableFolderTags"
      v-model="folderTagsManagerOpen"
    />

    <v-menu
      v-if="canOperate"
      v-model="contextMenu.open"
      :target="[contextMenu.x, contextMenu.y]"
      :close-on-content-click="true"
      content-class="media-folder-browser__places-menu"
    >
      <v-list density="compact">
        <v-list-item
          v-if="contextMenu.entry"
          prepend-icon="mdi-folder-open-outline"
          :title="t('folders_browser.open_folder')"
          slim
          @click="contextMenu.entry && onEntryActivate(contextMenu.entry)"
        />
        <v-list-item
          v-if="contextMenu.entry"
          prepend-icon="mdi-pencil-outline"
          :title="`${t('folders_browser.rename_entry')}  F2`"
          slim
          @click="contextMenu.entry && openRename(contextMenu.entry)"
        />
        <v-list-item
          v-if="contextMenu.entry"
          prepend-icon="mdi-delete-outline"
          base-color="error"
          :title="`${t('common.delete')}  Del`"
          slim
          @click="contextMenu.entry && requestDelete(contextMenu.entry)"
        />
        <v-divider v-if="contextMenu.entry" class="my-1"/>
        <v-list-item
          prepend-icon="mdi-folder-plus-outline"
          :title="t('folders_browser.new_folder')"
          slim
          @click="openNameDialog('folder')"
        />
        <v-list-item
          v-if="!foldersOnly"
          prepend-icon="mdi-file-plus-outline"
          :title="t('folders_browser.new_file')"
          slim
          @click="openNameDialog('file')"
        />
      </v-list>
    </v-menu>

    <v-dialog v-if="canOperate" v-model="nameDialog.open" width="420" :persistent="nameDialog.busy">
      <v-card rounded="xl">
        <v-card-title class="pt-4 px-5">{{ nameDialogTitle }}</v-card-title>
        <v-card-text class="px-5 pb-2">
          <v-text-field
            ref="nameInput"
            v-model="nameDialog.name"
            density="compact"
            variant="outlined"
            rounded="lg"
            hide-details="auto"
            autofocus
            :label="nameDialogLabel"
            :disabled="nameDialog.busy"
            :error-messages="nameDialog.error ? [nameDialog.error] : []"
            @keydown.enter.prevent="submitNameDialog"
          />
        </v-card-text>
        <v-card-actions class="px-5 pb-4">
          <v-spacer/>
          <v-btn variant="text" rounded="pill" :disabled="nameDialog.busy" @click="nameDialog.open = false">
            {{ t('common.cancel') }}
          </v-btn>
          <v-btn
            color="primary" variant="flat" rounded="pill"
            :loading="nameDialog.busy" :disabled="!nameDialog.name.trim()"
            @click="submitNameDialog"
          >
            {{ nameDialog.mode === 'rename' ? t('folders_browser.rename_entry') : t('common.create') }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>

    <v-dialog v-if="canOperate" v-model="deleteDialog.open" width="420" :persistent="deleteDialog.busy">
      <v-card rounded="xl">
        <v-card-text class="pt-5 px-5">
          {{ t('folders_browser.delete_selected_confirm', {count: deleteDialog.entries.length}) }}
          <div v-if="deleteDialog.entries.length === 1" class="text-caption text-medium-emphasis mt-1 text-truncate">
            {{ deleteDialog.entries[0].name }}
          </div>
        </v-card-text>
        <v-card-actions class="px-5 pb-4">
          <v-spacer/>
          <v-btn variant="text" rounded="pill" :disabled="deleteDialog.busy" @click="deleteDialog.open = false">
            {{ t('common.cancel') }}
          </v-btn>
          <v-btn
            color="error" variant="flat" rounded="pill" autofocus
            :loading="deleteDialog.busy" @click="confirmDelete"
          >
            {{ t('common.delete') }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>
  </div>
</template>

<script setup lang="ts">
import {formatDisplayPath} from '@/utils/displayPath'
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue'
import {loadFolderFavorites, saveFolderFavorites, type FolderFavorite} from '@/services/folderFavorites'
import {useAppStore} from '@/stores/app'
import {useI18n} from 'vue-i18n'
import {typedApi} from '@/services/typedApi'
import type {BrowseDirectoryEntry, BrowseDirectoryLoader, BrowseDirectoryResult, BrowsePlace} from '@/services/typedApi/browse'
import {getReadableFileSize} from '@/services/formatUtils'
import {failedEntriesReason, folderOperationErrorText} from '@/utils/folderOperationError'
import {setNotification} from '@/services/notificationService'
import FolderTagsMenu from '@/components/dialogs/FolderTagsMenu.vue'
import DialogFolderTagsManager from '@/components/dialogs/DialogFolderTagsManager.vue'
import DialogSelectedPaths from '@/components/dialogs/DialogSelectedPaths.vue'
import MediaSelectedPaths from './MediaSelectedPaths.vue'
import {
  canGoFolderHistoryBack,
  canGoFolderHistoryForward,
  emptyFolderNavHistory,
  recordFolderNavPath,
  seedFolderNavHistory,
  stepFolderNavHistory,
} from '@/utils/folderNavHistory'

const props = withDefaults(defineProps<{
  /** Optional provider: the same browser can display remote files. */
  directoryLoader?: BrowseDirectoryLoader
  /** Display provider folder names instead of opaque remote IDs. */
  pathTitles?: Record<string, string>
  errorMessage?: (error: unknown) => string
  favoritesScope?: string
  hideFavorites?: boolean
  disabled?: boolean
  selectAddableOnly?: boolean
  baseUrl: string
  path: string
  extensions?: string
  selectedPaths: string[]
  places?: BrowsePlace[]
  activePlaceId?: string | null
  /** Folder picker mode: directories only, no media badges/filters. */
  foldersOnly?: boolean
  hideFileDetails?: boolean
  /** Show only directories + files matching these extensions (no media badges). */
  fileExtensions?: string[]
  /** Show row checkboxes and selection toolbar actions. */
  showSelection?: boolean
  /** List the whole selection, including other folders, with a way to remove each entry. */
  showSelectedPaths?: boolean
  /** Optional provider-specific path instructions in the selection dialog. */
  selectionHint?: string
  /** Replaces the "folder is empty" line, e.g. when there is no folder to open. */
  emptyText?: string
  /** Stretch list to fill parent height (side panel). */
  fillHeight?: boolean
  /** Allow editing / viewing tags on folders. */
  enableFolderTags?: boolean
  /** Rename / create / delete files and folders. Defaults to on for the local file system only. */
  allowFileOperations?: boolean
  /**
   * Library-folder chooser: places as a chip bar above the explorer,
   * hide right-side actions except visibility options.
   */
  chooserMode?: boolean
}>(), {
  allowFileOperations: undefined,
  places: () => [],
  activePlaceId: null,
  foldersOnly: false,
  fileExtensions: () => [],
  showSelection: true,
  fillHeight: false,
  enableFolderTags: true,
  chooserMode: false,
})


const emit = defineEmits<{
  'update:path': [value: string]
  'update:selectedPaths': [value: string[]]
  selectPlace: [path: string]
  visibleEntries: [entries: BrowseDirectoryEntry[]]
  loading: [loading: boolean]
  showHidden: [showHidden: boolean]
  favoriteTitles: [titles: Record<string, string>]
}>()

const {t} = useI18n()
const favoritesApp = useAppStore()
const favoritesKey = computed(() => props.favoritesScope || JSON.stringify([favoritesApp.dbPath, props.baseUrl, 'local']))
const favorites = ref<FolderFavorite[]>([])
const favoritePathTitles = ref<Record<string, string>>({})
watch(favoritesKey, scope => {
  favorites.value = loadFolderFavorites(scope)
  favoritePathTitles.value = {}
}, {immediate: true})
const isFavorite = computed(() => favorites.value.some(item => item.path === currentPath.value))
function removeFavorite(path: string) {
  favorites.value = favorites.value.filter(item => item.path !== path)
  saveFolderFavorites(favoritesKey.value, favorites.value)
}
function toggleFavorite() {
  if (!currentPath.value || loading.value || props.disabled || error.value) return
  if (isFavorite.value) { removeFavorite(currentPath.value); return }
  if (favorites.value.length >= 100) return
  const crumbs = breadcrumbItems.value
  const title = crumbs.map(item => item.title).join(' / ').replace(/^\/ \/ /, '/ ')
  favorites.value.push({path: currentPath.value, title,
    pathTitles: Object.fromEntries(crumbs.map(item => [item.path, item.title]))})
  saveFolderFavorites(favoritesKey.value, favorites.value)
}
function openFavorite(favorite: FolderFavorite) {
  favoritePathTitles.value = {...favoritePathTitles.value, ...favorite.pathTitles}
  emit('favoriteTitles', favorite.pathTitles || {})
  navigateTo(favorite.path)
}

const skeletonRows = computed(() => [132, 92, 176, 212, 148, 248, 108, 184, 224, 160].map((nameWidth, index) => ({
  nameWidth,
  namePercent: [58, 40, 72, 86, 62, 94, 46, 76, 90, 66][index],
  sizeWidth: [38, 48, 42, 54][index % 4],
  isDirectory: props.foldersOnly || index < 3,
})))

const loading = ref(false)
const error = ref('')
const truncated = ref(false)
const parentPath = ref<string | null>(null)
const rootPath = ref<string | null>(null)
const currentPath = ref('')
const editingPath = ref(false)
const pathInput = ref<HTMLInputElement | null>(null)

async function startPathEditing() {
  if (loading.value || props.disabled) return
  editingPath.value = true
  await nextTick()
  // Keep typing local to the input: reactive text would rerender the file list
  // on every keystroke. Read the final value only when submitting.
  if (pathInput.value) pathInput.value.value = props.path || currentPath.value
  pathInput.value?.focus()
  pathInput.value?.select()
}

function submitPath() {
  const targetPath = pathInput.value?.value.trim()
  if (!targetPath || loading.value || props.disabled) return
  editingPath.value = false
  navigateTo(targetPath)
}
const entries = ref<BrowseDirectoryEntry[]>([])
const hideInLibrary = ref(false)
const hideNonMedia = ref(false)
const showHidden = ref(false)
const serverPlatform = ref('')
type SortKey = 'name' | 'size' | 'mtime'
const sortKey = ref<SortKey>('name')
const sortDesc = ref(false)
const folderTagsManagerOpen = ref(false)
const folderTagsByPath = ref<Record<string, Array<{
  tagId: number
  metaId: number
  name: string
  color?: string | null
}>>>({})

function canonicalizeFolderPath(folderPath: string): string {
  return String(folderPath || '').trim().replace(/[\\/]+$/, '')
}

watch(folderTagsManagerOpen, (open, wasOpen) => {
  if (!open && wasOpen) void reloadFolderTags()
})

function folderTagChips(folderPath: string) {
  const key = canonicalizeFolderPath(folderPath)
  return folderTagsByPath.value[key] || []
}

async function reloadFolderTags() {
  if (!props.enableFolderTags) {
    folderTagsByPath.value = {}
    return
  }

  const paths = [
    currentPath.value,
    ...entries.value.filter((entry) => entry.isDirectory).map((entry) => entry.path),
  ]
    .map(canonicalizeFolderPath)
    .filter(Boolean)

  if (!paths.length) {
    folderTagsByPath.value = {}
    return
  }

  try {
    const res = await typedApi.getTagsInFoldersByPaths(paths)
    const next: typeof folderTagsByPath.value = {}
    for (const [path, rows] of Object.entries(res.data || {})) {
      const key = canonicalizeFolderPath(path)
      next[key] = (rows || []).map((row) => {
        const tag = (row as {tag?: {name?: string; color?: string | null}}).tag
        return {
          tagId: Number(row.tagId),
          metaId: Number(row.metaId),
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

const selectedPaths = computed(() => new Set(props.selectedPaths))
const selectionEditorOpen = ref(false)
function editSelection() {
  if (props.disabled || loading.value) return
  selectionEditorOpen.value = true
}

/** Windows/Linux: classic yellow; macOS: Finder-like blue. */
const isMacServer = computed(() => serverPlatform.value === 'darwin')
const folderIconColor = computed(() => (isMacServer.value ? undefined : 'amber-darken-2'))
const folderIconStyle = computed(() => (
  isMacServer.value ? {color: '#5AC8FA'} : undefined
))

const isFilePicker = computed(() => props.fileExtensions.length > 0)
const allowedFileExtensions = computed(() =>
  new Set(props.fileExtensions.map((ext) => ext.replace(/^\./, '').toLowerCase())),
)

const displayOptionsActive = computed(() => {
  if (showHidden.value) return true
  if (props.foldersOnly || isFilePicker.value) return false
  return hideInLibrary.value || hideNonMedia.value
})

const visibleEntries = computed(() => {
  const filtered = entries.value.filter((entry) => {
    if (props.foldersOnly) return entry.isDirectory
    if (isFilePicker.value) {
      if (entry.isDirectory) return true
      return Boolean(entry.extension && allowedFileExtensions.value.has(entry.extension))
    }
    if (entry.isDirectory) return true
    if (hideInLibrary.value && entry.inLibrary) return false
    if (hideNonMedia.value && !entry.addable && !entry.inLibrary) return false
    return true
  })

  const direction = sortDesc.value ? -1 : 1
  return [...filtered].sort((a, b) => {
    // Keep folders above files, like Finder with “folders on top”.
    if (a.isDirectory !== b.isDirectory) return a.isDirectory ? -1 : 1

    let cmp = 0
    if (sortKey.value === 'size') {
      cmp = (a.size ?? -1) - (b.size ?? -1)
    } else if (sortKey.value === 'mtime') {
      cmp = (a.mtimeMs ?? 0) - (b.mtimeMs ?? 0)
    } else {
      cmp = a.name.localeCompare(b.name, undefined, {sensitivity: 'base', numeric: true})
    }
    if (cmp === 0) {
      cmp = a.name.localeCompare(b.name, undefined, {sensitivity: 'base', numeric: true})
    }
    return cmp * direction
  })
})

const selectableEntries = computed(() => visibleEntries.value.filter(entry =>
  entry.isDirectory || ((!props.selectAddableOnly || entry.addable) && !entry.inLibrary),
))
const allVisibleSelected = computed(() => selectableEntries.value.every(entry => selectedPaths.value.has(entry.path)))

function selectAll() {
  if (props.disabled || loading.value || isFilePicker.value) return
  emitSelection(new Set([...selectedPaths.value, ...selectableEntries.value.map(entry => entry.path)]))
}

const breadcrumbItems = computed(() => {
  const root = rootPath.value
  const current = currentPath.value || props.path
  if (!root || !current) {
    return [{title: current || '/', path: current}]
  }

  const separator = root.includes('\\') ? '\\' : '/'
  const relative = current === root
    ? ''
    : current.slice(root.length).replace(/^[/\\]+/, '')
  const parts = relative ? relative.split(/[/\\]/).filter(Boolean) : []
  const items = [{title: props.pathTitles?.[root] || favoritePathTitles.value[root] || root.split(/[/\\]/).filter(Boolean).pop() || root, path: root}]

  let cursor = root
  for (const part of parts) {
    cursor = cursor.endsWith('/') || cursor.endsWith('\\')
      ? `${cursor}${part}`
      : `${cursor}${separator}${part}`
    items.push({title: props.pathTitles?.[cursor] || favoritePathTitles.value[cursor] || part, path: cursor})
  }
  return items
})

const knownPlaceIds = new Set([
  'home',
  'desktop',
  'documents',
  'downloads',
  'videos',
  'pictures',
  'music',
  'computer',
  'network',
])

function placeLabel(place: BrowsePlace): string {
  if (knownPlaceIds.has(place.id)) {
    return t(`media.adding.place_${place.id}`)
  }
  return place.name || formatDisplayPath(place.path)
}

function formatEntrySize(entry: BrowseDirectoryEntry): string {
  if (entry.isDirectory || entry.size == null) return ''
  return getReadableFileSize(entry.size)
}

function formatEntryMtime(entry: BrowseDirectoryEntry): string {
  if (entry.mtimeMs == null || !Number.isFinite(entry.mtimeMs)) return ''
  return new Date(entry.mtimeMs).toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  })
}

function toggleSort(key: SortKey) {
  if (sortKey.value === key) {
    sortDesc.value = !sortDesc.value
    return
  }
  sortKey.value = key
  // First click: name A→Z; size/date newest/largest first (Finder-like).
  sortDesc.value = key !== 'name'
}

let loadGeneration = 0
onBeforeUnmount(() => { loadGeneration++ })

async function loadDirectory(targetPath: string) {
  if (!targetPath) return
  const request = ++loadGeneration
  loading.value = true
  error.value = ''
  try {
    const input = {path: targetPath, extensions: props.extensions, showHidden: showHidden.value}
    const data: BrowseDirectoryResult = props.directoryLoader
      ? await props.directoryLoader(input)
      : (await typedApi.listBrowseDirectory(input)).data
    if (request !== loadGeneration) return
    currentPath.value = data.currentPath
    parentPath.value = data.parentPath
    rootPath.value = data.rootPath
    truncated.value = data.truncated
    serverPlatform.value = data.platform
    entries.value = data.entries
    if (data.currentPath !== props.path) {
      emit('update:path', data.currentPath)
    }
    await reloadFolderTags()
  } catch (err: unknown) {
    if (request !== loadGeneration) return
    const message = props.errorMessage?.(err) || folderOperationErrorText(err, t, t('media.adding.browser_load_error'))
    error.value = message
    entries.value = []
    folderTagsByPath.value = {}
  } finally {
    if (request === loadGeneration) loading.value = false
  }
}

function navigateTo(targetPath: string | null | undefined) {
  if (!targetPath || loading.value || props.disabled) return
  emit('update:path', targetPath)
}

const browseHistory = ref(emptyFolderNavHistory())
let suppressBrowseHistory = false

const canGoBack = computed(() => canGoFolderHistoryBack(browseHistory.value))
const canGoForward = computed(() => canGoFolderHistoryForward(browseHistory.value))
const canGoUp = computed(() => Boolean(parentPath.value))

function recordBrowseHistory(path: string) {
  if (suppressBrowseHistory) {
    suppressBrowseHistory = false
    return
  }
  if (browseHistory.value.entries.length === 0) {
    browseHistory.value = seedFolderNavHistory(path)
    return
  }
  browseHistory.value = recordFolderNavPath(browseHistory.value, path)
}

function goHistoryBack() {
  if (!canGoBack.value || loading.value || props.disabled) return
  const stepped = stepFolderNavHistory(browseHistory.value, -1)
  if (!stepped?.path) return
  suppressBrowseHistory = true
  browseHistory.value = stepped.history
  navigateTo(stepped.path)
}

function goHistoryForward() {
  if (!canGoForward.value || loading.value || props.disabled) return
  const stepped = stepFolderNavHistory(browseHistory.value, 1)
  if (!stepped?.path) return
  suppressBrowseHistory = true
  browseHistory.value = stepped.history
  navigateTo(stepped.path)
}

function goUp() {
  if (!canGoUp.value || loading.value || props.disabled) return
  navigateTo(parentPath.value)
}

watch(
  () => props.path,
  (path) => {
    if (path) recordBrowseHistory(path)
  },
  {immediate: true},
)

function emitSelection(next: Set<string>) {
  emit('update:selectedPaths', [...next].sort((a, b) => a.localeCompare(b)))
}

function toggleEntry(entry: BrowseDirectoryEntry, checked: boolean) {
  if (props.disabled || loading.value || (props.selectAddableOnly && !entry.isDirectory && !entry.addable)) return
  if (entry.inLibrary && !entry.isDirectory && !isFilePicker.value) return
  const next = new Set(selectedPaths.value)
  // File picker: keep a single selected file
  if (isFilePicker.value && !entry.isDirectory && checked) {
    emitSelection(new Set([entry.path]))
    return
  }
  if (checked) next.add(entry.path)
  else next.delete(entry.path)
  emitSelection(next)
}

function onEntryActivate(entry: BrowseDirectoryEntry) {
  if (props.disabled || loading.value) return
  cursorPath.value = entry.path
  if (entry.isDirectory) {
    navigateTo(entry.path)
    return
  }
  if (isFilePicker.value) {
    if (!props.showSelection) {
      emitSelection(new Set([entry.path]))
      return
    }
    toggleEntry(entry, !selectedPaths.value.has(entry.path))
    return
  }
  if (!props.showSelection) return
  if (entry.inLibrary) return
  toggleEntry(entry, !selectedPaths.value.has(entry.path))
}

function selectCurrentFolder() {
  if (!currentPath.value || props.disabled || loading.value) return
  const next = new Set(selectedPaths.value)
  next.add(currentPath.value)
  emitSelection(next)
}

function clearSelection() {
  if (props.disabled || loading.value) return
  emitSelection(new Set())
}

watch(
  () => [props.path, props.extensions, props.baseUrl, showHidden.value, props.directoryLoader] as const,
  ([nextPath]) => {
    if (nextPath) void loadDirectory(nextPath)
  },
  {immediate: true},
)
async function refresh() {
  if (!props.disabled) await loadDirectory(currentPath.value || props.path)
}

/* ---------- keyboard: type-ahead, cursor, file operations ---------- */

const listEl = ref<HTMLElement | null>(null)
const cursorPath = ref<string | null>(null)
const modKey = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl'
const canOperate = computed(() => (props.allowFileOperations ?? !props.directoryLoader) && !props.disabled)
const inlinePlaces = computed(() => props.chooserMode)
const showFolderTagActions = computed(() => props.enableFolderTags && !props.chooserMode)
const showFavoriteActions = computed(() => !props.hideFavorites && !props.chooserMode)
const showOperateActions = computed(() => canOperate.value && !props.chooserMode)
/** Visibility toggles stay available even in chooser mode. */
const showViewOptions = computed(() => true)

function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.isContentEditable) return true
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true
  if (target instanceof HTMLInputElement) return !['checkbox', 'radio', 'button'].includes(target.type)
  return false
}

function setCursor(entry: BrowseDirectoryEntry | undefined) {
  if (!entry) return
  cursorPath.value = entry.path
  void nextTick(() => {
    const rows = listEl.value?.querySelectorAll<HTMLElement>('[data-entry-path]') || []
    for (const row of rows) {
      if (row.dataset.entryPath === entry.path) {
        row.scrollIntoView({block: 'nearest'})
        break
      }
    }
  })
}

function cursorIndex(): number {
  return cursorPath.value ? visibleEntries.value.findIndex((e) => e.path === cursorPath.value) : -1
}

function moveCursor(delta: number) {
  const list = visibleEntries.value
  if (!list.length) return
  const index = cursorIndex()
  const next = index < 0 ? (delta > 0 ? 0 : list.length - 1) : Math.min(list.length - 1, Math.max(0, index + delta))
  setCursor(list[next])
}

function stop(event: KeyboardEvent) {
  event.preventDefault()
  event.stopPropagation()
}

function onListKeydown(event: KeyboardEvent) {
  if (props.disabled || event.defaultPrevented || isTextEntry(event.target)) return
  if (loading.value) return
  const mod = event.metaKey || event.ctrlKey
  const list = visibleEntries.value
  const current = cursorIndex() >= 0 ? list[cursorIndex()] : undefined

  if (canOperate.value && mod && event.shiftKey && !event.altKey && event.code === 'KeyN') {
    stop(event); openNameDialog('folder'); return
  }
  if (canOperate.value && mod && event.altKey && !event.shiftKey && event.code === 'KeyN' && !props.foldersOnly) {
    stop(event); openNameDialog('file'); return
  }
  if (mod && !event.altKey && !event.shiftKey && event.code === 'KeyA' && props.showSelection && !isFilePicker.value) {
    stop(event); selectAll(); return
  }
  if (mod || event.altKey) {
    if (event.altKey && event.code === 'ArrowUp') { stop(event); goUp() }
    return
  }

  switch (event.code) {
    case 'ArrowDown': stop(event); moveCursor(1); return
    case 'ArrowUp': stop(event); moveCursor(-1); return
    case 'PageDown': stop(event); moveCursor(10); return
    case 'PageUp': stop(event); moveCursor(-10); return
    case 'Home': stop(event); setCursor(list[0]); return
    case 'End': stop(event); setCursor(list[list.length - 1]); return
    case 'F5': stop(event); void refresh(); return
    case 'F2':
      if (current && canOperate.value) { stop(event); openRename(current) }
      return
    case 'Delete':
      if (current && canOperate.value) { stop(event); requestDelete(current) }
      return
    case 'Enter':
    case 'NumpadEnter':
      if (current) { stop(event); onEntryActivate(current) }
      return
    case 'Backspace':
      stop(event)
      goUp()
      return
    default:
      break
  }

  if (event.code === 'Space') {
    if (current && props.showSelection) {
      stop(event)
      const entry = current
      if (!(entry.inLibrary && !entry.isDirectory && !isFilePicker.value)) {
        toggleEntry(entry, !selectedPaths.value.has(entry.path))
      }
    }
    return
  }
}

// Keep the keyboard working right after opening a folder or the dialog.
watch(loading, async (isLoading) => {
  if (isLoading) return
  await nextTick()
  const active = document.activeElement
  const root = listEl.value?.parentElement?.parentElement
  if (!active || active === document.body || (root?.contains(active) && !isTextEntry(active))) {
    listEl.value?.focus({preventScroll: true})
  }
})
watch(currentPath, () => { cursorPath.value = null })

const contextMenu = ref<{open: boolean; x: number; y: number; entry: BrowseDirectoryEntry | null}>({
  open: false, x: 0, y: 0, entry: null,
})

function onEntryContextMenu(event: MouseEvent, entry: BrowseDirectoryEntry) {
  if (!canOperate.value) return
  event.preventDefault()
  cursorPath.value = entry.path
  contextMenu.value = {open: true, x: event.clientX, y: event.clientY, entry}
}

const nameDialog = ref({
  open: false,
  mode: 'folder' as 'folder' | 'file' | 'rename',
  name: '',
  error: '',
  busy: false,
  target: null as BrowseDirectoryEntry | null,
})
const nameDialogTitle = computed(() => nameDialog.value.mode === 'rename'
  ? t('folders_browser.rename_entry')
  : nameDialog.value.mode === 'file' ? t('folders_browser.new_file') : t('folders_browser.new_folder'))
const nameDialogLabel = computed(() => nameDialog.value.mode === 'rename'
  ? t('folders_browser.rename_prompt')
  : nameDialog.value.mode === 'file' ? t('folders_browser.new_file_prompt') : t('folders_browser.new_folder_prompt'))

function openNameDialog(mode: 'folder' | 'file') {
  if (!canOperate.value || !currentPath.value || (mode === 'file' && props.foldersOnly)) return
  nameDialog.value = {open: true, mode, name: '', error: '', busy: false, target: null}
}

function openRename(entry: BrowseDirectoryEntry) {
  if (!canOperate.value) return
  nameDialog.value = {open: true, mode: 'rename', name: entry.name, error: '', busy: false, target: entry}
  // Select the base name only so a quick edit keeps the extension.
  void nextTick(() => setTimeout(() => {
    const input = document.querySelector<HTMLInputElement>('.v-dialog--active input, .v-overlay--active input')
    if (!input || input.value !== entry.name) return
    const dot = entry.isDirectory ? -1 : entry.name.lastIndexOf('.')
    input.setSelectionRange(0, dot > 0 ? dot : entry.name.length)
  }, 60))
}

function joinPath(parent: string, name: string): string {
  const sep = parent.includes('\\') ? '\\' : '/'
  return /[/\\]$/.test(parent) ? `${parent}${name}` : `${parent}${sep}${name}`
}

async function submitNameDialog() {
  const dlg = nameDialog.value
  const name = dlg.name.trim()
  if (dlg.busy || !currentPath.value) return
  if (!name || /[/\\]/.test(name) || name === '.' || name === '..') {
    dlg.error = t('folders_browser.name_invalid')
    return
  }
  dlg.busy = true
  dlg.error = ''
  try {
    let focusPath: string | null = null
    if (dlg.mode === 'rename' && dlg.target) {
      if (name !== dlg.target.name) {
        const {data} = await typedApi.renameEntry(dlg.target.path, name)
        focusPath = data.renamed
        if (selectedPaths.value.has(dlg.target.path)) {
          const next = new Set(selectedPaths.value)
          next.delete(dlg.target.path)
          next.add(data.renamed)
          emitSelection(next)
        }
        setNotification({type: 'success', title: t('folders_browser.rename_done', {name})})
      }
    } else if (dlg.mode === 'file') {
      focusPath = joinPath(currentPath.value, name)
      await typedApi.createFile(focusPath)
      setNotification({type: 'success', title: t('folders_browser.new_file_done', {name})})
    } else {
      focusPath = joinPath(currentPath.value, name)
      await typedApi.createFolder(focusPath)
      setNotification({type: 'success', title: t('folders_browser.new_folder_done', {name})})
    }
    dlg.open = false
    await refresh()
    if (focusPath) {
      const created = visibleEntries.value.find((e) => e.name === name)
      if (created) setCursor(created)
    }
    void nextTick(() => listEl.value?.focus({preventScroll: true}))
  } catch (err: unknown) {
    dlg.error = folderOperationErrorText(err, t, t('folders_browser.new_folder_error'))
  } finally {
    dlg.busy = false
  }
}

const deleteDialog = ref({open: false, busy: false, entries: [] as BrowseDirectoryEntry[]})

function requestDelete(entry: BrowseDirectoryEntry) {
  if (!canOperate.value) return
  // Deleting a row that is part of a multi-selection deletes the whole selection of this folder.
  const selectedHere = visibleEntries.value.filter((e) => selectedPaths.value.has(e.path))
  const entries = selectedHere.length > 1 && selectedPaths.value.has(entry.path) ? selectedHere : [entry]
  deleteDialog.value = {open: true, busy: false, entries}
}

async function confirmDelete() {
  const dlg = deleteDialog.value
  if (dlg.busy || !dlg.entries.length) return
  dlg.busy = true
  try {
    const {data} = await typedApi.deleteEntries(dlg.entries.map((e) => ({path: e.path, name: e.name})))
    const deleted = data.deleted?.length || 0
    const failed = data.failed?.length || 0
    if (deleted) setNotification({type: 'success', title: t('folders_browser.delete_selected_done', {count: deleted})})
    if (failed) setNotification({type: 'error', title: t('folders_browser.delete_selected_failed', {count: failed}), text: failedEntriesReason(data.failed, t)})
    if (deleted && selectedPaths.value.size) {
      const gone = new Set(data.deleted)
      emitSelection(new Set([...selectedPaths.value].filter((p) => !gone.has(p))))
    }
    const index = cursorIndex()
    dlg.open = false
    await refresh()
    const list = visibleEntries.value
    if (list.length) setCursor(list[Math.min(Math.max(index, 0), list.length - 1)])
    else cursorPath.value = null
    void nextTick(() => listEl.value?.focus({preventScroll: true}))
  } catch (err: unknown) {
    setNotification({type: 'error', title: folderOperationErrorText(err, t, t('folders_browser.delete_selected_failed', {count: dlg.entries.length}))})
  } finally {
    dlg.busy = false
  }
}

defineExpose({refresh})
watch(visibleEntries, value => emit('visibleEntries', value), {immediate: true})
watch(loading, value => emit('loading', value), {immediate: true})
watch(showHidden, value => emit('showHidden', value))
</script>

<style scoped>
.media-folder-browser__places-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 8px;
}

.media-folder-browser__place-chip {
  appearance: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin: 0;
  padding: 6px 10px;
  border-radius: 999px;
  border: 1px solid rgba(var(--v-theme-primary), 0.18);
  background: rgba(var(--v-theme-primary), 0.06);
  color: rgba(var(--v-theme-on-surface), 0.88);
  font: inherit;
  font-size: 0.8125rem;
  font-weight: 600;
  line-height: 1.2;
  cursor: pointer;
  max-width: 100%;
}

.media-folder-browser__place-chip span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.media-folder-browser__place-chip:hover:not(:disabled) {
  border-color: rgba(var(--v-theme-primary), 0.4);
  background: rgba(var(--v-theme-primary), 0.12);
}

.media-folder-browser__place-chip--active {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.18);
  color: rgb(var(--v-theme-primary));
}

.media-folder-browser__place-chip:disabled {
  opacity: 0.5;
  cursor: default;
}

.media-folder-browser__panel {
  border: 1px solid rgba(var(--v-theme-primary), 0.14);
  border-radius: 12px;
  overflow: hidden;
  background: rgb(var(--v-theme-surface));
}

.media-folder-browser__toolbar {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-bottom: 1px solid rgba(var(--v-theme-primary), 0.1);
  background: rgba(var(--v-theme-primary), 0.035);
}

.media-folder-browser__nav {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  flex: 1;
}

.media-folder-browser__nav-cluster {
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  padding: 2px;
  border-radius: 12px;
  background: rgba(var(--v-theme-surface), 0.92);
  border: 1px solid rgba(var(--v-theme-primary), 0.14);
  box-shadow: 0 1px 0 rgba(var(--v-theme-on-surface), 0.04);
}

.media-folder-browser__nav-btn {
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

.media-folder-browser__nav-btn + .media-folder-browser__nav-btn {
  margin-inline-start: 1px;
}

.media-folder-browser__nav-btn .v-icon {
  color: inherit;
  opacity: 1;
}

.media-folder-browser__nav-btn:hover:not(:disabled) {
  background: rgba(var(--v-theme-primary), 0.1);
}

.media-folder-browser__nav-btn:focus-visible {
  outline: 2px solid rgba(var(--v-theme-primary), 0.45);
  outline-offset: -2px;
}

.media-folder-browser__nav-btn:disabled {
  color: rgba(var(--v-theme-on-surface), 0.32);
  opacity: 1;
  cursor: default;
  pointer-events: none;
}

.media-folder-browser__nav-btn--on {
  background: rgba(var(--v-theme-primary), 0.12);
}

.media-folder-browser__nav-divider {
  width: 1px;
  height: 16px;
  margin: 0 2px;
  background: rgba(var(--v-theme-primary), 0.16);
  flex-shrink: 0;
}

.media-folder-browser__path {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: thin;
  padding: 2px;
}

.media-folder-browser__path-editor {
  flex: 1;
  min-width: 0;
}

.media-folder-browser__path-input {
  width: 100%;
  height: 32px;
  padding: 0 8px;
  border: 1px solid rgb(var(--v-theme-primary));
  border-radius: 8px;
  background: rgb(var(--v-theme-surface));
  color: inherit;
  font: inherit;
  font-size: 0.8125rem;
}

.media-folder-browser__path-input:focus-visible {
  outline: 2px solid rgba(var(--v-theme-primary), 0.45);
}

.media-folder-browser__edit-path {
  flex-shrink: 0;
}

.media-folder-browser__path-sep {
  flex-shrink: 0;
  color: rgba(var(--v-theme-on-surface), 0.32);
}

.media-folder-browser__path-seg {
  appearance: none;
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  max-width: 160px;
  min-width: 0;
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
  cursor: pointer;
  transition: background-color 140ms ease, color 140ms ease;
}

.media-folder-browser__path-seg-label {
  display: block;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.media-folder-browser__path-seg:hover:not(:disabled) {
  background: rgba(var(--v-theme-primary), 0.08);
  color: rgb(var(--v-theme-primary));
}

.media-folder-browser__path-seg:focus-visible {
  outline: 2px solid rgba(var(--v-theme-primary), 0.45);
  outline-offset: 0;
}

.media-folder-browser__path-seg:disabled {
  opacity: 0.55;
  cursor: default;
}

.media-folder-browser__path-seg--current {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.media-folder-browser__path-seg--current:hover:not(:disabled) {
  background: rgb(var(--v-theme-primary));
  color: rgb(var(--v-theme-on-primary));
}

.media-folder-browser__actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.media-folder-browser__selected-count {
  flex-shrink: 0;
  font-size: 0.7rem;
  color: rgba(var(--v-theme-on-surface), 0.55);
  white-space: nowrap;
}

.media-folder-browser__selection-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 10px;
  flex-shrink: 0;
  border-top: 1px solid rgba(var(--v-theme-primary), 0.1);
  background: rgba(var(--v-theme-primary), 0.035);
}

.media-folder-browser__selection-bar--with-extra { flex-wrap: wrap; }

.media-folder-browser__selection-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 2px;
  margin-left: auto;
}

.media-folder-browser__selection-settings {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 2px;
}

.media-folder-browser__selection-controls {
  display: flex;
  align-items: center;
  gap: 2px;
}

.media-folder-browser__view-btn--on {
  background: rgba(var(--v-theme-primary), 0.18) !important;
}

.media-folder-browser__list {
  max-height: 300px;
  overflow: auto;
  outline: none;
}

.media-folder-browser__list [data-entry-path] {
  /* Keep the keyboard cursor clear of the sticky column header. */
  scroll-margin-top: 36px;
}

.media-folder-browser__row--cursor {
  box-shadow: inset 0 0 0 2px rgba(var(--v-theme-primary), 0.55);
  background: rgba(var(--v-theme-primary), 0.08);
}

.media-folder-browser__list:not(:focus-within) .media-folder-browser__row--cursor {
  box-shadow: inset 0 0 0 1px rgba(var(--v-theme-primary), 0.3);
}

.media-folder-browser__header {
  display: flex;
  align-items: center;
  gap: 8px;
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 4px 16px 4px 40px;
  border-bottom: 1px solid rgba(var(--v-border-color), var(--v-border-opacity));
  background: rgb(var(--v-theme-surface));
  color: rgba(var(--v-theme-on-surface), 0.6);
  font-size: 0.6875rem;
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.media-folder-browser__header--selectable {
  padding-left: 72px;
}

.media-folder-browser--entry-actions .media-folder-browser__header {
  padding-right: 64px;
}

.media-folder-browser__entry-actions {
  width: 32px;
  display: flex;
  justify-content: flex-end;
}

.media-folder-browser__sort {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
  cursor: pointer;
  user-select: none;
}

.media-folder-browser__sort:hover,
.media-folder-browser__sort--active {
  color: rgba(var(--v-theme-on-surface), 0.9);
}

.media-folder-browser__sort:disabled {
  cursor: default;
}

.media-folder-browser__col--size.media-folder-browser__sort,
.media-folder-browser__col--mtime.media-folder-browser__sort {
  justify-content: flex-end;
}

.media-folder-browser__row-body {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-width: 0;
}

.media-folder-browser__col {
  flex: 0 0 auto;
  min-width: 0;
  font-size: 0.75rem;
  line-height: 1.2;
}

.media-folder-browser__col--name {
  flex: 1 1 auto;
}

.media-folder-browser__tag-chips {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  max-width: 100%;
  vertical-align: middle;
}

.media-folder-browser__col--size {
  width: 72px;
  text-align: end;
  font-variant-numeric: tabular-nums;
}

.media-folder-browser__col--mtime {
  width: 148px;
  text-align: end;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.media-folder-browser__col--status {
  width: 96px;
  display: flex;
  justify-content: flex-end;
}

.media-folder-browser__empty {
  padding: 28px 16px;
  text-align: center;
  color: rgba(var(--v-theme-on-surface), 0.6);
  font-size: 0.8125rem;
}

.media-folder-browser__skeleton-check {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 30px;
}

.media-folder-browser__skeleton-icon {
  opacity: 0.22;
}

.media-folder-browser__bone {
  position: relative;
  display: block;
  max-width: 100%;
  height: 10px;
  overflow: hidden;
  border-radius: 3px;
  background: rgba(var(--v-theme-on-surface), 0.08);
}

.media-folder-browser__bone::after {
  content: '';
  position: absolute;
  inset: 0;
  background: linear-gradient(100deg, transparent 20%, rgba(var(--v-theme-on-surface), 0.09) 50%, transparent 80%);
  animation: media-folder-browser-shimmer 1.6s ease-in-out infinite;
}

.media-folder-browser__col--size .media-folder-browser__bone,
.media-folder-browser__col--mtime .media-folder-browser__bone {
  margin-left: auto;
}

.media-folder-browser__bone--check {
  width: 16px;
  height: 16px;
  background: transparent;
  border: 2px solid rgba(var(--v-theme-on-surface), 0.12);
}

.media-folder-browser__bone--date {
  width: 112px;
}

.media-folder-browser__bone--dash {
  height: 2px;
}

.media-folder-browser__bone--badge {
  width: 68px;
  height: 18px;
}

.media-folder-browser__bone--action {
  width: 18px;
  height: 18px;
  border-radius: 50%;
}

@keyframes media-folder-browser-shimmer {
  from { transform: translateX(-100%); }
  to { transform: translateX(100%); }
}

@media (prefers-reduced-motion: reduce) {
  .media-folder-browser__bone::after {
    animation: none;
    display: none;
  }
}

.media-folder-browser__check {
  margin-inline-end: 12px;
}

.media-folder-browser--fill {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
}

.media-folder-browser--fill .media-folder-browser__panel {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.media-folder-browser--fill .media-folder-browser__list {
  max-height: none;
  flex: 1;
  min-height: 0;
}

.media-folder-browser__list :deep(.v-list-item__prepend > .v-list-item__spacer) {
  width: 6px;
  flex: 0 0 6px;
}

.media-folder-browser__icon {
  margin-inline-end: 0;
  font-size: 18px;
}

.media-folder-browser__list :deep(.v-list-item) {
  min-height: 30px;
  padding-top: 0;
  padding-bottom: 0;
}

/* Finder-like zebra stripes */
.media-folder-browser__list :deep(.v-list-item:nth-child(even):not(.v-list-item--active)) {
  background: rgba(var(--v-theme-on-surface), 0.035);
}

.media-folder-browser__list :deep(.v-list-item:hover:not(.v-list-item--active)) {
  background: rgba(var(--v-theme-on-surface), 0.06);
}

.media-folder-browser__list :deep(.v-list-item--active) {
  background: rgba(var(--v-theme-primary), 0.16);
}

.media-folder-browser__list :deep(.v-list-item__content) {
  overflow: hidden;
}

.media-folder-browser__list :deep(.v-list-item__prepend),
.media-folder-browser__list :deep(.v-list-item__append) {
  align-self: center;
}

.media-folder-browser__list :deep(.v-checkbox) {
  --v-input-control-height: 30px;
}

.media-folder-browser__list :deep(.v-selection-control) {
  min-height: 30px;
}

@media (max-width: 720px) {
  .media-folder-browser__col--mtime,
  .media-folder-browser__header .media-folder-browser__col--mtime {
    display: none;
  }

  .media-folder-browser__col--status {
    width: 84px;
  }
}

@media (max-width: 600px) {
  .media-folder-browser__toolbar {
    flex-wrap: wrap;
  }

  .media-folder-browser__nav {
    flex: 1 0 100%;
  }

  .media-folder-browser--entry-actions .media-folder-browser__col--status {
    display: none;
  }

  /* Two rows on a phone: import settings as equal icon-over-label buttons, then the counter with selection controls. */
  .media-folder-browser__selection-bar {
    flex-wrap: wrap;
  }

  .media-folder-browser__selection-actions,
  .media-folder-browser__selection-settings :deep(.media-import-options__actions) {
    display: contents;
  }

  .media-folder-browser__selection-settings {
    order: -1;
    flex: 1 0 100%;
    flex-wrap: nowrap;
    align-items: stretch;
  }

  .media-folder-browser__selection-settings :deep(.v-btn) {
    flex: 1 1 0;
    grid-template: "prepend" auto "content" auto / minmax(0, 1fr);
    align-content: start;
    row-gap: 2px;
    min-width: 0;
    height: auto;
    padding: 6px 4px;
    font-size: .6875rem;
  }

  .media-folder-browser__selection-settings :deep(.v-btn .v-btn__prepend) {
    justify-content: center;
    margin-inline: 0;
  }

  .media-folder-browser__selection-settings :deep(.v-btn .v-btn__append) {
    display: none;
  }

  .media-folder-browser__selection-settings :deep(.v-btn .v-btn__content) {
    white-space: normal;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }

  .media-folder-browser__selection-controls {
    margin-left: auto;
  }

  .media-folder-browser__selection-divider {
    display: none;
  }
}
</style>

<style>
.media-folder-browser__favorites-menu {
  border-radius: 22px;
}

.media-folder-browser__favorites-menu > .v-list {
  min-width: min(240px, calc(100vw - 32px));
  border: 1px solid rgba(var(--v-theme-on-surface), .1);
  border-radius: inherit;
}

.media-folder-browser__favorites-menu .v-list-item--active > .v-list-item__overlay {
  opacity: .08;
}

.v-overlay.media-folder-browser__favorite-tooltip {
  z-index: 2810 !important;
}

.media-folder-browser__places-menu {
  min-width: 0 !important;
}

.media-folder-browser__places-menu .v-list {
  padding: 4px !important;
  max-height: min(360px, 50vh);
  overflow-y: auto;
}

.media-folder-browser__places-menu .v-list-item {
  min-height: 32px !important;
  padding-inline: 8px !important;
  border-radius: 8px;
}

.media-folder-browser__places-menu .v-list-item__prepend {
  margin-inline-end: 0 !important;
}

.media-folder-browser__places-menu .v-list-item__prepend > .v-icon {
  font-size: 16px !important;
  opacity: 0.85;
}

.media-folder-browser__places-menu .v-list-item__prepend .v-list-item__spacer {
  width: 8px !important;
}

.media-folder-browser__places-menu .v-list-item-title {
  font-size: 0.75rem !important;
  line-height: 1.2 !important;
}
</style>
