<template>
  <v-navigation-drawer
    app
    clipped
    disable-resize-watcher
    :permanent="!sidebarHidden"
    :temporary="sidebarHidden"
    :scrim="false"
    :model-value="!sidebarHidden || peek.open.value"
    :width="collapsed ? railWidth : fullWidth"
    class="sidebar-browser"
    :class="{
      'sidebar-browser--rail': collapsed,
      'sidebar-browser--chrome-preview': chromePreview,
      'sidebar-browser--peek': sidebarHidden,
      'sidebar-browser--peek-animated': peekAnimated,
    }"
    @update:model-value="onDrawerModel"
    @mouseenter="sidebarHidden && peek.enter('drawer')"
    @mouseleave="sidebarHidden && peek.leave('drawer')"
  >
    <div
      v-if="chromePreview"
      class="sidebar-chrome-preview"
      :class="{'sidebar-chrome-preview--titlebar': trafficLightsVisible}"
    >
      <!-- macOS: title bar row shared with the traffic lights; empty space drags the window. -->
      <div v-if="trafficLightsVisible" class="sidebar-chrome-titlebar">
        <v-btn
          v-if="!collapsed"
          icon
          variant="text"
          size="small"
          class="sidebar-chrome-toggle"
          :aria-label="sidebarHidden ? t('browser_layout.expand_sidebar') : t('browser_layout.collapse_sidebar')"
          @click="toggleCollapsed"
        >
          <v-tooltip activator="parent" location="end">
            <span class="d-inline-flex align-center ga-2">
              <span>{{ sidebarHidden ? t('browser_layout.expand_sidebar') : t('browser_layout.collapse_sidebar') }}</span>
              <v-hotkey keys="b" variant="flat"/>
            </span>
          </v-tooltip>
          <v-icon size="18">mdi-dock-left</v-icon>
        </v-btn>
        <div
          v-if="!collapsed"
          ref="titlebarActionsHost"
          class="sidebar-chrome-actions"
        />
      </div>
      <div class="sidebar-chrome-row">
        <!-- Collapsed under the macOS traffic lights the content header shows this toggle instead. -->
        <v-btn
          v-if="!trafficLightsVisible"
          icon
          variant="text"
          size="small"
          class="sidebar-chrome-toggle"
          :aria-label="sidebarHidden ? t('browser_layout.expand_sidebar') : t('browser_layout.collapse_sidebar')"
          @click="toggleCollapsed"
        >
          <v-tooltip activator="parent" location="end">
            <span class="d-inline-flex align-center ga-2">
              <span>{{ sidebarHidden ? t('browser_layout.expand_sidebar') : t('browser_layout.collapse_sidebar') }}</span>
              <v-hotkey keys="b" variant="flat"/>
            </span>
          </v-tooltip>
          <v-icon size="18">mdi-dock-left</v-icon>
        </v-btn>
        <div ref="utilitiesHost" class="sidebar-chrome-preview__utilities">
          <!-- Peeking out, the header keeps the real search; this copy of its button opens the same palette. -->
          <div v-if="sidebarHidden" class="d-flex align-center">
            <div class="d-flex align-center app-header__search">
              <AppBarButton
                :action="appShell.showGlobalSearch"
                :text="t('appbar.buttons.search')"
                icon="magnify"
                hotkey="slash"
              />
            </div>
          </div>
        </div>
        <div
          v-if="!trafficLightsVisible || collapsed"
          ref="rowActionsHost"
          class="sidebar-chrome-actions"
        />
      </div>
    </div>
    <div
      v-if="collapsed"
      class="sidebar-browser__rail"
    >
      <v-tooltip
        v-for="link in railLibraryLinks"
        :key="link.key"
        location="end"
      >
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            :to="link.to"
            :exact="Boolean(link.exact)"
            :active="isNavLinkActive(link)"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :class="{'sidebar-browser__rail-btn--active': isNavLinkActive(link)}"
            :aria-label="link.title"
          >
            <v-icon
              size="20"
              :icon="link.icon"
            />
          </v-btn>
        </template>
        <span>{{ link.title }}</span>
      </v-tooltip>

      <div
        v-if="railMetaCategoryLinks.length"
        class="sidebar-browser__rail-divider"
      />

      <v-tooltip
        v-for="link in railMetaCategoryLinks"
        :key="link.key"
        location="end"
      >
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            :to="link.to"
            :exact="link.exact"
            :active="isNavLinkActive(link)"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :class="{'sidebar-browser__rail-btn--active': isNavLinkActive(link)}"
            :aria-label="link.title"
          >
            <v-icon
              size="20"
              :icon="link.icon"
            />
          </v-btn>
        </template>
        <span>{{ link.title }}</span>
      </v-tooltip>

      <div class="sidebar-browser__rail-spacer" />

      <v-tooltip
        v-if="metaArray.length"
        location="end"
      >
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            :to="allTagsLink.to"
            :exact="allTagsLink.exact"
            :active="isAllTagsActive"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :class="{'sidebar-browser__rail-btn--active': isAllTagsActive}"
            :aria-label="allTagsLink.title"
          >
            <v-icon
              size="20"
              :icon="allTagsLink.icon"
            />
          </v-btn>
        </template>
        <span>{{ allTagsLink.title }}</span>
      </v-tooltip>

      <!-- Same order as the expanded footer: Inbox, Trash, Settings. -->
      <div class="sidebar-browser__rail-divider" />

      <v-tooltip
        v-if="showInbox"
        location="end"
      >
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :disabled="watcherBusy"
            :aria-label="t('media_inbox.nav')"
            @click="openInbox()"
          >
            <v-icon size="20" icon="mdi-inbox-outline"/>
            <span
              v-if="!watcherBusy && (inboxBadgeCount > 0 || inboxLostCount > 0)"
              class="sidebar-browser__rail-dots"
            >
              <span v-if="inboxBadgeCount > 0" class="sidebar-browser__rail-dot sidebar-browser__rail-dot--new"/>
              <span v-if="inboxLostCount > 0" class="sidebar-browser__rail-dot sidebar-browser__rail-dot--lost"/>
            </span>
          </v-btn>
        </template>
        <div class="d-flex flex-column ga-1">
          <span>{{ t('media_inbox.nav') }}</span>
          <span v-if="inboxBadgeCount > 0 && !watcherBusy">{{ t('media_inbox.tab_new') }}: {{ formatCount(inboxBadgeCount) }}</span>
          <span v-if="inboxLostCount > 0 && !watcherBusy">{{ t('media_inbox.tab_lost') }}: {{ formatCount(inboxLostCount) }}</span>
        </div>
      </v-tooltip>

      <v-tooltip
        v-if="showTrash"
        location="end"
      >
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :aria-label="trashLink.title"
            @click="openTrash()"
          >
            <v-icon
              size="20"
              :icon="trashLink.icon"
            />
          </v-btn>
        </template>
        <span>{{ trashLink.title }}</span>
      </v-tooltip>

      <v-tooltip location="end">
        <template #activator="{ props: tipProps }">
          <v-btn
            v-bind="tipProps"
            :to="settingsLink.to"
            :active="isSettingsActive"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__rail-btn"
            :class="{'sidebar-browser__rail-btn--active': isSettingsActive}"
            :aria-label="settingsLink.title"
          >
            <v-icon
              size="20"
              :icon="settingsLink.icon"
            />
          </v-btn>
        </template>
        <span>{{ settingsLink.title }}</span>
      </v-tooltip>

      <!-- With change history hidden the menu would hold only Help: show Help itself instead. -->
      <v-btn
        v-if="chromePreview && !showHistoryInMenu"
        icon
        variant="text"
        size="small"
        class="sidebar-browser__rail-btn"
        :aria-label="t('appbar.buttons.help')"
        @click="dialogsStore.documentation = true"
      >
        <v-tooltip activator="parent" location="end">{{ t('appbar.buttons.help') }}</v-tooltip>
        <v-icon size="20">mdi-help-circle-outline</v-icon>
      </v-btn>
      <v-btn
        v-if="chromePreview && showHistoryInMenu"
        ref="moreTriggerRail"
        icon
        variant="text"
        size="small"
        class="sidebar-browser__rail-btn"
        :aria-label="t('appbar.buttons.more')"
      >
        <v-tooltip activator="parent" location="end">{{ t('appbar.buttons.more') }}</v-tooltip>
        <v-icon size="20">mdi-dots-horizontal</v-icon>
      </v-btn>

      <div v-if="!chromePreview" class="sidebar-browser__rail-divider" />

      <v-btn
        v-if="!chromePreview"
        class="sidebar-browser__rail-btn sidebar-browser__rail-btn--muted"
        icon
        variant="text"
        size="small"
        :aria-label="t('browser_layout.expand_sidebar')"
        @click="toggleCollapsed"
      >
        <v-tooltip activator="parent" location="end">
          <span class="d-inline-flex align-center ga-2">
            <span>{{ t('browser_layout.expand_sidebar') }}</span>
            <v-hotkey keys="b" variant="flat"/>
          </span>
        </v-tooltip>
        <v-icon size="18">mdi-dock-left</v-icon>
      </v-btn>
    </div>

    <div
      v-else
      class="sidebar-browser__expanded"
    >
      <section class="sidebar-browser__group sidebar-browser__group--library">
        <div class="sidebar-section">
          <button
            type="button"
            class="sidebar-section__toggle"
            :aria-expanded="libraryOpen || libraryEditMode"
            @click="libraryOpen = !libraryOpen"
          >
            <v-icon
              size="14"
              class="sidebar-section__chevron"
              :class="{'sidebar-section__chevron--closed': !libraryOpen && !libraryEditMode}"
            >
              mdi-chevron-down
            </v-icon>
            <span class="sidebar-section__label">{{ t('navigation.section_library') }}</span>
          </button>
          <div
            v-if="advancedUi"
            class="sidebar-section__actions"
            :class="{'sidebar-section__actions--pinned': libraryEditMode}"
          >
            <v-btn
              icon
              size="x-small"
              data-feature-hint="edit-library-nav"
              :variant="libraryEditMode ? 'flat' : 'text'"
              :color="libraryEditMode ? 'primary' : undefined"
              :aria-label="libraryEditMode
                ? t('navigation.done_editing_menu')
                : t('navigation.edit_menu_items')"
              @click="libraryEditMode = !libraryEditMode"
            >
              <v-tooltip activator="parent" location="bottom">
                {{ libraryEditMode
                  ? t('navigation.done_editing_menu')
                  : t('navigation.edit_menu_items') }}
              </v-tooltip>
              <v-icon size="16">
                {{ libraryEditMode ? 'mdi-check' : 'mdi-pencil-outline' }}
              </v-icon>
            </v-btn>
          </div>
        </div>

        <v-expand-transition>
          <div v-show="libraryOpen || libraryEditMode">
            <v-list
              nav
              density="compact"
              class="sidebar-browser__nav"
            >
              <Draggable
                v-model="libraryEditRows"
                item-key="key"
                handle=".sidebar-browser__library-drag"
                :animation="200"
                ghost-class="sidebar-browser__library-ghost"
                :disabled="!libraryEditMode"
                @start="libraryDragging = true"
                @end="onLibraryReorderEnd"
              >
                <template #item="{element: link}">
                  <v-list-item
                    v-show="libraryEditMode || (!link.hidden && !isSimpleHiddenLink(link.key))"
                    :to="libraryEditMode ? undefined : link.to"
                    :title="link.title"
                    :exact="link.exact"
                    :active="!libraryEditMode && isNavLinkActive(link)"
                    :ripple="!libraryEditMode"
                    color="primary"
                    :link="!libraryEditMode"
                    class="sidebar-browser__library-item"
                    :class="{
                      'sidebar-browser__library-item--editing': libraryEditMode,
                      'sidebar-browser__library-item--hidden': link.hidden,
                    }"
                  >
                    <template #prepend>
                      <v-icon
                        v-if="libraryEditMode"
                        size="16"
                        class="sidebar-browser__library-drag text-medium-emphasis"
                        :aria-label="t('navigation.reorder_library_item')"
                      >
                        mdi-drag-vertical
                      </v-icon>
                      <v-icon
                        :icon="link.icon"
                        size="20"
                      />
                    </template>
                    <template
                      v-if="!libraryEditMode && navCount(link.key) != null"
                      #append
                    >
                      <span
                        class="sidebar-browser__nav-count"
                        :title="String(navCount(link.key))"
                      >{{ formatCount(navCount(link.key)!) }}</span>
                    </template>
                    <template
                      v-else-if="libraryEditMode"
                      #append
                    >
                      <v-btn
                        icon
                        size="x-small"
                        variant="text"
                        class="sidebar-browser__library-visibility"
                        :aria-label="link.hidden
                          ? t('meta.settings.show_in_navigation')
                          : t('meta.settings.hide_in_navigation')"
                        :disabled="togglingLibraryKey === link.key"
                        @click.stop="onToggleLibraryHidden(link.key)"
                      >
                        <v-icon size="16">
                          {{ link.hidden ? 'mdi-eye-off-outline' : 'mdi-eye-outline' }}
                        </v-icon>
                      </v-btn>
                    </template>
                  </v-list-item>
                </template>
              </Draggable>
            </v-list>
          </div>
        </v-expand-transition>
      </section>

      <!-- Open tabs, when the "tabs in the sidebar" option moves them here from the header. -->
      <section
        v-if="showTabsSection"
        class="sidebar-browser__group sidebar-browser__tabs"
      >
        <div class="sidebar-section">
          <button
            type="button"
            class="sidebar-section__toggle"
            :aria-expanded="tabsOpen"
            @click="tabsOpen = !tabsOpen"
          >
            <v-icon
              size="14"
              class="sidebar-section__chevron"
              :class="{'sidebar-section__chevron--closed': !tabsOpen}"
            >
              mdi-chevron-down
            </v-icon>
            <span class="sidebar-section__label">{{ t('tabs.section') }}</span>
          </button>
          <div class="sidebar-section__actions">
            <v-btn
              icon
              size="x-small"
              variant="text"
              :aria-label="t('tabs.show_in_header')"
              @click="void setOption('0', 'tabsInSidebar')"
            >
              <v-tooltip activator="parent" location="bottom">
                {{ t('tabs.show_in_header') }}
              </v-tooltip>
              <v-icon size="16">mdi-arrow-up</v-icon>
            </v-btn>
          </div>
        </div>
        <SidebarTabs v-show="tabsOpen"/>
      </section>

      <section
        v-if="!advancedUi"
        class="sidebar-browser__group sidebar-browser__more"
      >
        <div class="sidebar-section">
          <button
            type="button"
            class="sidebar-section__toggle"
            :aria-expanded="moreOpen"
            @click="moreOpen = !moreOpen"
          >
            <v-icon
              size="14"
              class="sidebar-section__chevron"
              :class="{'sidebar-section__chevron--closed': !moreOpen}"
            >
              mdi-chevron-down
            </v-icon>
            <span class="sidebar-section__label">{{ t('navigation.more') }}</span>
          </button>
        </div>

        <v-expand-transition>
          <div v-show="moreOpen">
            <v-list
              nav
              density="compact"
              class="sidebar-browser__nav"
            >
              <v-list-item
                :to="allTagsLink.to"
                :title="allTagsLink.title"
                :exact="allTagsLink.exact"
                :active="isAllTagsActive"
                color="primary"
                link
              >
                <template #prepend>
                  <v-icon
                    :icon="allTagsLink.icon"
                    size="20"
                  />
                </template>
              </v-list-item>
              <v-list-item
                v-if="simpleMarkersLink"
                :to="simpleMarkersLink.to"
                :title="simpleMarkersLink.title"
                :exact="simpleMarkersLink.exact"
                :active="isNavLinkActive(simpleMarkersLink)"
                color="primary"
                link
              >
                <template #prepend>
                  <v-icon
                    :icon="simpleMarkersLink.icon"
                    size="20"
                  />
                </template>
              </v-list-item>
            </v-list>
          </div>
        </v-expand-transition>
      </section>

      <section
        v-if="advancedUi"
        class="sidebar-browser__group sidebar-browser__tags"
        :class="{'sidebar-browser__tags--closed': !tagsOpen}"
      >
        <div class="sidebar-section">
          <button
            type="button"
            class="sidebar-section__toggle"
            :aria-expanded="tagsOpen"
            @click="tagsOpen = !tagsOpen"
          >
            <v-icon
              size="14"
              class="sidebar-section__chevron"
              :class="{'sidebar-section__chevron--closed': !tagsOpen}"
            >
              mdi-chevron-down
            </v-icon>
            <span class="sidebar-section__label">{{ t('navigation.section_tags') }}</span>
          </button>
          <div
            class="sidebar-section__actions"
            :class="{'sidebar-section__actions--pinned': tagsEditMode}"
          >
            <v-btn
              v-if="tagsEditMode"
              icon
              size="x-small"
              variant="flat"
              color="primary"
              :aria-label="t('navigation.done_editing_menu')"
              @click="tagsEditMode = false"
            >
              <v-tooltip activator="parent" location="bottom">
                {{ t('navigation.done_editing_menu') }}
              </v-tooltip>
              <v-icon size="16">mdi-check</v-icon>
            </v-btn>
            <v-menu
              v-else
              location="bottom end"
              :transition="false"
              content-class="app-bar-more-menu"
            >
              <template #activator="{props: tagsMenuProps}">
                <v-btn
                  icon
                  size="x-small"
                  variant="text"
                  :aria-label="t('browser_layout.tags_actions')"
                  v-bind="tagsMenuProps"
                >
                  <v-icon size="16">mdi-dots-horizontal</v-icon>
                </v-btn>
              </template>
              <v-list
                density="compact"
                class="context-menu"
                :lines="false"
                nav
                rounded="lg"
                min-width="220"
              >
                <v-list-item
                  link
                  :prepend-icon="allTagsLink.icon"
                  :title="allTagsLink.title"
                  :to="allTagsLink.to"
                  :exact="allTagsLink.exact"
                  :active="isAllTagsActive"
                  color="primary"
                />
                <v-list-item
                  link
                  :prepend-icon="tagsAllExpanded ? 'mdi-unfold-less-horizontal' : 'mdi-unfold-more-horizontal'"
                  :title="tagsAllExpanded
                    ? t('browser_layout.collapse_all_categories')
                    : t('browser_layout.expand_all_categories')"
                  @click="toggleAllTagCategories"
                />
                <v-list-item
                  link
                  prepend-icon="mdi-plus"
                  :title="t('all_tags.add_category')"
                  @click="openCreateCategoryFromSidebar"
                />
                <v-list-item
                  link
                  prepend-icon="mdi-pencil-outline"
                  :title="t('navigation.edit_menu_items')"
                  @click="tagsEditMode = true"
                />
                <div
                  class="context-menu__divider"
                  role="separator"
                />
                <ContextMenuHint>
                  <span class="context-menu__hint-line">
                    {{ t('browser_layout.tag_click_hint_open') }}
                  </span>
                  <span class="context-menu__hint-line context-menu__hint-chord">
                    <v-hotkey
                      keys="meta"
                      variant="flat"
                      class="context-menu__hint-key"
                    />
                    <span>{{ t('browser_layout.tag_click_hint_filter') }}</span>
                  </span>
                </ContextMenuHint>
              </v-list>
            </v-menu>
          </div>
        </div>

        <div
          v-show="tagsOpen"
          class="sidebar-browser__scroll"
        >
          <div class="sidebar-browser__tags-panel">
            <SidebarTagsBrowser
              ref="tagsBrowserRef"
              :edit-mode="tagsEditMode"
              @all-expanded-change="tagsAllExpanded = $event"
            />
          </div>
        </div>
      </section>

      <div class="sidebar-browser__footer">
        <button
          v-if="showInbox"
          type="button"
          class="sidebar-browser__footer-main sidebar-browser__footer-item sidebar-browser__inbox"
          :class="{'sidebar-browser__inbox--attention': inboxBadgeCount > 0 || inboxLostCount > 0}"
          :disabled="watcherBusy"
          @click="openInbox()"
        >
          <v-icon size="20" icon="mdi-inbox-outline"/>
          <span class="sidebar-browser__footer-label">{{ t('media_inbox.nav') }}</span>
          <span class="sidebar-browser__inbox-counts">
            <v-progress-circular
              v-if="watcherBusy"
              indeterminate
              size="14"
              width="2"
            />
            <template v-else>
              <span
                v-if="inboxBadgeCount > 0"
                class="sidebar-browser__inbox-pill sidebar-browser__inbox-pill--new"
              >
                <v-tooltip activator="parent" location="top">{{ t('media_inbox.tab_new') }}</v-tooltip>
                <v-icon size="12" icon="mdi-plus"/>{{ formatCount(inboxBadgeCount) }}
              </span>
              <span
                v-if="inboxLostCount > 0"
                class="sidebar-browser__inbox-pill sidebar-browser__inbox-pill--lost"
              >
                <v-tooltip activator="parent" location="top">{{ t('media_inbox.tab_lost') }}</v-tooltip>
                <v-icon size="12" icon="mdi-link-variant-off"/>{{ formatCount(inboxLostCount) }}
              </span>
            </template>
          </span>
        </button>

        <button
          v-if="showTrash"
          type="button"
          class="sidebar-browser__footer-main sidebar-browser__footer-item"
          @click="openTrash()"
        >
          <v-icon size="20" :icon="trashLink.icon"/>
          <span class="sidebar-browser__footer-label">{{ trashLink.title }}</span>
        </button>

        <div class="sidebar-browser__footer-row">
          <router-link
            :to="settingsLink.to"
            class="sidebar-browser__footer-main"
            :class="{'sidebar-browser__footer-main--active': isSettingsActive}"
            draggable="false"
          >
            <v-icon
              size="20"
              :icon="settingsLink.icon"
            />
            <span class="sidebar-browser__footer-label">{{ settingsLink.title }}</span>
          </router-link>

          <!-- With change history hidden the menu would hold only Help: show Help itself instead. -->
          <v-btn
            v-if="chromePreview && !showHistoryInMenu"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__footer-btn"
            :aria-label="t('appbar.buttons.help')"
            @click="dialogsStore.documentation = true"
          >
            <v-tooltip activator="parent" location="top">{{ t('appbar.buttons.help') }}</v-tooltip>
            <v-icon size="20">mdi-help-circle-outline</v-icon>
          </v-btn>
          <v-btn
            v-if="chromePreview && showHistoryInMenu"
            ref="moreTriggerFooter"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__footer-btn"
            :aria-label="t('appbar.buttons.more')"
          >
            <v-tooltip activator="parent" location="top">{{ t('appbar.buttons.more') }}</v-tooltip>
            <v-icon size="20">mdi-dots-horizontal</v-icon>
          </v-btn>

          <v-btn
            v-if="!chromePreview"
            icon
            variant="text"
            size="small"
            class="sidebar-browser__footer-btn"
            :aria-label="t('browser_layout.collapse_sidebar')"
            @click="toggleCollapsed"
          >
            <v-tooltip activator="parent" location="top">
              <span class="d-inline-flex align-center ga-2">
                <span>{{ t('browser_layout.collapse_sidebar') }}</span>
                <v-hotkey keys="b" variant="flat"/>
              </span>
            </v-tooltip>
            <v-icon size="18">mdi-dock-left</v-icon>
          </v-btn>
        </div>
      </div>
    </div>

    <!-- Rarely used tools, next to Settings: one menu for both the rail and the footer button. -->
    <v-menu
      v-if="chromePreview && showHistoryInMenu && moreActivator"
      v-model="moreMenuOpen"
      :activator="moreActivator"
      :location="collapsed ? 'end bottom' : 'top end'"
      :transition="false"
      content-class="app-bar-more-menu"
    >
      <v-list
        density="compact"
        class="context-menu"
        :lines="false"
        nav
        rounded="lg"
        min-width="200"
      >
        <v-list-item
          link
          prepend-icon="mdi-history"
          :title="t('change_history.title')"
          @click="changeHistoryOpen = true"
        />
        <v-list-item
          link
          prepend-icon="mdi-help-circle-outline"
          :title="t('appbar.buttons.help')"
          @click="dialogsStore.documentation = true"
        />
      </v-list>
    </v-menu>
    <DialogChangeHistory
      v-if="chromePreview && showHistoryInMenu"
      v-model="changeHistoryOpen"
    >
      <!-- Opened from the menu item; no default trigger button. -->
      <template #activator/>
    </DialogChangeHistory>
    <!-- Hidden sidebar: resting the pointer at the left edge of the window slides it out. -->
    <Teleport to="body">
      <div
        v-if="sidebarHidden"
        class="sidebar-peek-edge"
        :style="{width: `${SIDEBAR_PEEK_EDGE_WIDTH}px`}"
        aria-hidden="true"
        @mouseenter="peek.enter('edge')"
        @mouseleave="peek.leave('edge')"
      />
    </Teleport>
  </v-navigation-drawer>
</template>

<script setup lang="ts">
import {useMacTrafficLights} from '@/composable/useMacTrafficLights'
import {SIDEBAR_PEEK_EDGE_WIDTH, useSidebarPeek} from '@/composable/useSidebarPeek'
import {useAppShell} from '@/composable/appShell'
import AppBarButton from '@/components/app/appbar/AppBarButton.vue'
import {useDialogsStore} from '@/stores/dialogs'
import type {ComponentPublicInstance} from 'vue'

import {computed, defineAsyncComponent, onMounted, onUnmounted, ref, watch} from 'vue'
import {useRoute} from 'vue-router'
import {useI18n} from 'vue-i18n'
import {useItemsStore} from '@/stores/items'
import {useMarksStore} from '@/stores/marks'
import {useSettingsStore} from '@/stores/settings'
import {setOption} from '@/services/settingsService'
import {
  useLibraryNavItems,
  type LibraryNavEditItem,
  type LibraryNavLink,
} from '@/composable/useLibraryNavItems'
import {isLibraryNavLinkActive} from '@/utils/libraryNavActive'
import {typedApi} from '@/services/typedApi'
import {useEventBus} from '@/utils/eventBus'
import SidebarTagsBrowser from '@/components/app/SidebarTagsBrowser.vue'
import ContextMenuHint from '@/components/elements/ContextMenuHint.vue'
import {useAppStore} from '@/stores/app'
import {useNavigationLayout} from '@/composable/useNavigationLayout'

const SidebarTabs = defineAsyncComponent(() => import('@/components/app/SidebarTabs.vue'))

const Draggable = defineAsyncComponent(() => import('vuedraggable'))
const DialogChangeHistory = defineAsyncComponent(() => import('@/components/dialogs/DialogChangeHistory.vue'))

const tagsEditMode = ref(false)
const libraryEditMode = ref(false)
const libraryDragging = ref(false)
const libraryEditRows = ref<LibraryNavEditItem[]>([])
const togglingLibraryKey = ref<string | null>(null)
const tagsAllExpanded = ref(true)
const tagsBrowserRef = ref<{
  toggleAllCategories: () => void
  openCreateCategory: () => void
} | null>(null)
const baseNavCounts = ref<Record<string, number>>({})
/** Filtered media-type counts kept after leaving /media until filters are cleared. */
const filteredMediaCounts = ref<Record<string, number>>({})
/** Filtered markers count kept after leaving /markers until filters/search are cleared. */
const filteredMarkersCount = ref<number | null>(null)
let navCountsRequestToken = 0
let navCountsTimer: ReturnType<typeof setTimeout> | null = null
const {t, locale} = useI18n()
const route = useRoute()
const itemsStore = useItemsStore()
const marksStore = useMarksStore()
const {chromePreview = false} = defineProps<{chromePreview?: boolean}>()
const emit = defineEmits<{
  /** Host for search and licence hints (the app bar teleports them here). */
  'chrome-host-ready': [element: HTMLElement | null]
  /** Host for the compact actions (more menu, notifications). */
  'chrome-actions-host-ready': [element: HTMLElement | null]
}>()
const {trafficLightsVisible} = useMacTrafficLights()
const dialogsStore = useDialogsStore()
const moreMenuOpen = ref(false)
const changeHistoryOpen = ref(false)
// Rail and footer never exist together, so the menu follows whichever trigger is on screen.
const moreTriggerRail = ref<ComponentPublicInstance | null>(null)
const moreTriggerFooter = ref<ComponentPublicInstance | null>(null)
const moreActivator = computed(() => {
  const trigger = moreTriggerRail.value ?? moreTriggerFooter.value
  return trigger?.$el instanceof HTMLElement ? trigger.$el : undefined
})
const utilitiesHost = ref<HTMLElement | null>(null)
// Actions sit next to the traffic lights when the sidebar is wide enough, otherwise under them.
const titlebarActionsHost = ref<HTMLElement | null>(null)
const rowActionsHost = ref<HTMLElement | null>(null)
const actionsHost = computed(() => titlebarActionsHost.value ?? rowActionsHost.value)

const settingsStore = useSettingsStore()
// The more menu exists only when it has more than Help to offer.
const showHistoryInMenu = computed(() => settingsStore.showHistoryInAppBar === '1')
const eventBus = useEventBus()

const fullWidth = 260
// macOS draws the traffic lights at x=18 and they are ~62pt wide: a 52px rail would cut through
// them, so the collapsed sidebar widens to hold them centred (18pt on both sides).
const railWidth = computed(() => (chromePreview && trafficLightsVisible.value ? 98 : 52))

/** The sidebarCollapsed setting: the sidebar is hidden and only peeks out on hover, like the Claude app. */
const sidebarHidden = computed(() => settingsStore.sidebarCollapsed === '1')
// The compact rail is off for now: a collapsed sidebar hides completely and the header shows the toggle.
// The rail markup below stays, driven by `collapsed`, so the rail can come back.
const collapsed = computed(() => false)

const peek = useSidebarPeek()
const appShell = useAppShell()
// Search and actions live in the pinned sidebar's header. While it is hidden they stay in the
// content header, also while it peeks out (the peek shows its own search button, see the template).
watch(
  () => [utilitiesHost.value, sidebarHidden.value] as const,
  ([element, hidden]) => emit('chrome-host-ready', hidden ? null : element),
  {immediate: true, flush: 'post'},
)
watch(
  () => [actionsHost.value, sidebarHidden.value] as const,
  ([element, hidden]) => emit('chrome-actions-host-ready', hidden ? null : element),
  {immediate: true, flush: 'post'},
)
// Pinning or hiding the sidebar (button, B, menu) ends a peek at once. Right after hiding, the
// pointer often rests on the header toggle: it peeks again only after leaving and coming back.
watch(sidebarHidden, (hidden) => peek.close({suppressHover: hidden}))
// Slide only for the peek; pinning and hiding stay instant like the system sidebars.
const peekAnimated = ref(false)
let peekAnimationTimer: ReturnType<typeof setTimeout> | null = null
watch(peek.open, (open) => {
  if (peekAnimationTimer) clearTimeout(peekAnimationTimer)
  peekAnimationTimer = null
  if (open) {
    peekAnimated.value = true
    return
  }
  peekAnimationTimer = setTimeout(() => {
    peekAnimated.value = false
  }, 300)
})
onUnmounted(() => {
  if (peekAnimationTimer) clearTimeout(peekAnimationTimer)
})

/** Vuetify closes a temporary drawer itself (Escape, swipe); follow it. */
function onDrawerModel(open: boolean): void {
  if (!open && sidebarHidden.value) peek.close()
}

// Simple mode keeps the sidebar to the essentials: tag categories, library editing and
// markers are for the advanced interface. All tags and markers stay one click away under "More".
const advancedUi = computed(() => settingsStore.advancedUi === '1')
const SIMPLE_HIDDEN_LIBRARY_KEYS = ['markers']
function isSimpleHiddenLink(key: string): boolean {
  return !advancedUi.value && SIMPLE_HIDDEN_LIBRARY_KEYS.includes(key)
}
const moreOpen = ref(false)

const LIBRARY_OPEN_STORAGE_KEY = 'mediachips.sidebarLibraryOpen'

function readLibraryOpen(): boolean {
  try {
    return localStorage.getItem(LIBRARY_OPEN_STORAGE_KEY) !== '0'
  } catch {
    return true
  }
}

const libraryOpen = ref(readLibraryOpen())

watch(libraryOpen, (open) => {
  try {
    localStorage.setItem(LIBRARY_OPEN_STORAGE_KEY, open ? '1' : '0')
  } catch {
    // storage unavailable — keep in-memory state only
  }
})

const appStore = useAppStore()
const {useSidebarTabs} = useNavigationLayout()
const showTabsSection = computed(() => useSidebarTabs.value && appStore.tabs.length > 0)
const TABS_OPEN_STORAGE_KEY = 'mediachips.sidebarTabsOpen'

function readTabsSectionOpen(): boolean {
  try {
    return localStorage.getItem(TABS_OPEN_STORAGE_KEY) !== '0'
  } catch {
    return true
  }
}

const tabsOpen = ref(readTabsSectionOpen())

watch(tabsOpen, (open) => {
  try {
    localStorage.setItem(TABS_OPEN_STORAGE_KEY, open ? '1' : '0')
  } catch {
    // storage unavailable — keep in-memory state only
  }
})

const TAGS_OPEN_STORAGE_KEY = 'mediachips.sidebarTagsOpen'

function readTagsOpen(): boolean {
  try {
    return localStorage.getItem(TAGS_OPEN_STORAGE_KEY) !== '0'
  } catch {
    return true
  }
}

const tagsOpen = ref(readTagsOpen())

watch(tagsOpen, (open) => {
  try {
    localStorage.setItem(TAGS_OPEN_STORAGE_KEY, open ? '1' : '0')
  } catch {
    // storage unavailable — keep in-memory state only
  }
})

function formatCount(value: number): string {
  try {
    return value.toLocaleString(locale.value)
  } catch {
    return String(value)
  }
}

function toggleCollapsed(): void {
  void setOption(sidebarHidden.value ? '0' : '1', 'sidebarCollapsed')
}

function isNavLinkActive(link: LibraryNavLink): boolean {
  return isLibraryNavLinkActive(link, route)
}

const isSettingsActive = computed(() => route.path.startsWith('/settings'))

const {
  metaArray,
  metaVisibleLeaves,
  mediaTypes,
  libraryLinks,
  libraryEditItems,
  settingsLink,
  allTagsLink,
  trashLink,
  metaLink,
  showTrash,
  showInbox,
  inboxBadgeCount,
  inboxLostCount,
  watcherBusy,
  openInbox,
  openTrash,
  setLibraryNavOrder,
  toggleLibraryNavHidden,
} = useLibraryNavItems()

const metaCategoryLinks = computed(() =>
  metaVisibleLeaves.value.map((meta) => metaLink(meta)),
)
const railMetaCategoryLinks = computed(() => (advancedUi.value ? metaCategoryLinks.value : []))
const railLibraryLinks = computed(() => libraryLinks.value.filter((link) => !isSimpleHiddenLink(link.key)))
const simpleMarkersLink = computed(() => libraryLinks.value.find((link) => link.key === 'markers'))

function libraryEditItemsEqual(a: LibraryNavEditItem[], b: LibraryNavEditItem[]): boolean {
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (a[i].key !== b[i].key) return false
    if (a[i].hidden !== b[i].hidden) return false
    if (a[i].title !== b[i].title) return false
    if (a[i].icon !== b[i].icon) return false
  }
  return true
}

watch(
  libraryEditItems,
  (items) => {
    if (libraryDragging.value) return
    if (libraryEditItemsEqual(libraryEditRows.value, items)) return
    libraryEditRows.value = items.map((item) => ({...item}))
  },
  {immediate: true},
)

async function onLibraryReorderEnd(): Promise<void> {
  libraryDragging.value = false
  await setLibraryNavOrder(libraryEditRows.value.map((item) => item.key))
}

async function onToggleLibraryHidden(key: string): Promise<void> {
  if (togglingLibraryKey.value === key) return
  togglingLibraryKey.value = key
  try {
    await toggleLibraryNavHidden(key)
  } finally {
    togglingLibraryKey.value = null
  }
}

const isAllTagsActive = computed(() => route.path === '/tags')

function toggleAllTagCategories() {
  tagsBrowserRef.value?.toggleAllCategories()
}

watch(tagsEditMode, (editing) => {
  if (editing) tagsOpen.value = true
})

function openCreateCategoryFromSidebar() {
  tagsOpen.value = true
  tagsBrowserRef.value?.openCreateCategory()
}

const activeMediaTypeKey = computed(() => {
  if (itemsStore.type !== 'media') return null
  const id = Number(itemsStore.environment?.media_type_id)
  if (!Number.isFinite(id) || id <= 0) return null
  return `media-${id}`
})

const hasActiveMediaFilters = computed(() => {
  if ((itemsStore.filters || []).some((filter) => filter?.active)) return true
  if (itemsStore.find_duplicates) return true
  return Boolean(itemsStore.listScopeIds?.length)
})

const hasActiveMarkerFilters = computed(() => {
  if (String(marksStore.search || '').trim()) return true

  const defaults = marksStore.getDefaultTypes(marksStore.filterMetas)
  const selected = marksStore.selectedTypes.map(String)
  if (!selected.length) return true
  if (selected.length !== defaults.length) return true

  const selectedSet = new Set(selected)
  return defaults.some((type) => !selectedSet.has(String(type)))
})

const navCounts = computed(() => {
  const next = {
    ...baseNavCounts.value,
    ...filteredMediaCounts.value,
  }

  if (filteredMarkersCount.value != null) {
    next.markers = filteredMarkersCount.value
  }

  return next
})

function navCount(key: string): number | null {
  if (!(key in navCounts.value)) return null
  return navCounts.value[key]
}

function syncFilteredMediaCount() {
  if (!route.path.startsWith('/media')) return
  const key = activeMediaTypeKey.value
  if (!key || !itemsStore.isFiltersLoaded) return

  if (hasActiveMediaFilters.value) {
    filteredMediaCounts.value = {
      ...filteredMediaCounts.value,
      [key]: Number(itemsStore.totalFiltered) || 0,
    }
    return
  }

  if (!(key in filteredMediaCounts.value)) return
  const {[key]: _removed, ...rest} = filteredMediaCounts.value
  filteredMediaCounts.value = rest
}

function syncFilteredMarkersCount() {
  if (!route.path.startsWith('/markers')) return
  if (!marksStore.isLoaded) return

  if (hasActiveMarkerFilters.value) {
    filteredMarkersCount.value = Number(marksStore.totalFiltered) || 0
    return
  }

  filteredMarkersCount.value = null
}

async function loadNavCounts() {
  const token = ++navCountsRequestToken
  try {
    const {data} = await typedApi.getHomeNavCounts()
    if (token !== navCountsRequestToken) return

    const next: Record<string, number> = {}

    for (const mediaType of mediaTypes.value) {
      next[`media-${mediaType.id}`] = 0
    }

    for (const row of data.byType || []) {
      const id = Number(row.mediaTypeId)
      if (!Number.isFinite(id)) continue
      next[`media-${id}`] = Number(row.count) || 0
    }

    next.playlists = Number(data.playlists) || 0
    next.markers = Number(data.markers) || 0

    baseNavCounts.value = next
    syncFilteredMediaCount()
    syncFilteredMarkersCount()
  } catch (error) {
    if (token !== navCountsRequestToken) return
    console.error(error)
  }
}

function scheduleLoadNavCounts() {
  if (navCountsTimer != null) clearTimeout(navCountsTimer)
  navCountsTimer = setTimeout(() => {
    navCountsTimer = null
    void loadNavCounts()
  }, 150)
}

onMounted(() => {
  void loadNavCounts()
  eventBus.on('library:nav-counts-changed', scheduleLoadNavCounts)
})

onUnmounted(() => {
  if (navCountsTimer != null) clearTimeout(navCountsTimer)
  eventBus.off('library:nav-counts-changed', scheduleLoadNavCounts)
})

watch(
  () => [
    activeMediaTypeKey.value,
    itemsStore.totalFiltered,
    itemsStore.isFiltersLoaded,
    hasActiveMediaFilters.value,
    route.path,
  ],
  () => {
    syncFilteredMediaCount()
  },
)

watch(
  () => [
    marksStore.totalFiltered,
    marksStore.isLoaded,
    marksStore.search,
    marksStore.selectedTypes.slice(),
    marksStore.filterMetas.length,
    hasActiveMarkerFilters.value,
    route.path,
  ],
  () => {
    syncFilteredMarkersCount()
  },
)

watch(
  () => mediaTypes.value.map((item) => item.id).join(','),
  () => {
    scheduleLoadNavCounts()
  },
)

watch(
  () => route.fullPath,
  (path, prev) => {
    if (path === prev) return
    const touchesLibrary = (
      path.startsWith('/media')
      || prev?.startsWith('/media')
      || path.startsWith('/playlists')
      || prev?.startsWith('/playlists')
      || path.startsWith('/markers')
      || prev?.startsWith('/markers')
      || path === '/'
      || prev === '/'
    )
    if (touchesLibrary) scheduleLoadNavCounts()
  },
)
</script>

<style scoped lang="scss">
.sidebar-browser {
  --sb-hover: rgba(var(--v-theme-on-surface), 0.06);
  --sb-active-bg: rgba(var(--v-theme-primary), 0.12);
  --sb-active-fg: rgb(var(--v-theme-primary));
  --sb-border: rgba(var(--v-theme-on-surface), 0.08);
  --sb-radius: 10px;

  border-right: 1px solid var(--sb-border) !important;
  /* Collapse and expand at once, like the system sidebars. */
  transition: none !important;

  /* Peeking out over the page: an opaque floating panel that slides in and out. */
  &.sidebar-browser--peek {
    /* Over the header and the inspector (layout items sit near 1000), under menus and dialogs. */
    z-index: 1010 !important;
    background: rgb(var(--v-theme-surface)) !important;
    /* Off screen the drawer is only translated away: its shadow would still fall on the page. */
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0), 8px 0 32px rgba(0, 0, 0, 0) !important;

    &.v-navigation-drawer--active {
      box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.04), 8px 0 32px rgba(0, 0, 0, 0.16) !important;
    }
  }

  &.sidebar-browser--peek-animated {
    transition: transform 0.2s cubic-bezier(0.2, 0, 0, 1), box-shadow 0.2s ease-out !important;
  }

  :deep(a.v-list-item),
  :deep(.v-list-item--link) {
    text-decoration: none;
  }

  :deep(.v-navigation-drawer__content) {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  /* Kill the legacy absolute inset scroll hack if a class leaks back in — it paints
     Tags over Library/Tabs/Footer when the drawer height chain breaks. */
  :deep(.scrollable),
  :deep(.scrollable.vertical) {
    position: static !important;
    height: auto !important;
    overflow: visible !important;
  }

  :deep(.scrollable-child) {
    position: static !important;
    inset: auto !important;
    top: auto !important;
    right: auto !important;
    bottom: auto !important;
    left: auto !important;
    overflow: visible !important;
  }
}

/* ---------- Rail (collapsed) ---------- */

.sidebar-browser--rail {
  :deep(.v-navigation-drawer__content) {
    overflow: hidden;
  }
}

.sidebar-browser--chrome-preview {
  .sidebar-browser__expanded, .sidebar-browser__rail {
    flex: 1 1 0;
    min-height: 0;
  }
}

.sidebar-chrome-preview {
  flex-shrink: 0;
  /* No divider under the header any more: the sections start right below the search. */
  padding: 12px 10px 2px;

  &--titlebar {
    padding-top: 0;
  }

  &:not(.sidebar-chrome-preview--titlebar) {
    padding-top: 0;

    .sidebar-chrome-row {
      min-height: 48px;
    }
  }
}

/* Same height as the content header and the traffic lights row (trafficLightPosition y=17). */
.sidebar-chrome-titlebar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: var(--mac-titlebar-height, 48px);
  margin-bottom: 2px;
  /* Room for the three window buttons drawn by macOS at x=18. */
  padding-inline-start: var(--mac-traffic-lights-width, 78px);
  -webkit-app-region: drag;
}

.sidebar-chrome-row {
  display: flex;
  align-items: center;
  gap: 4px;
}

.sidebar-chrome-toggle {
  flex-shrink: 0;
  -webkit-app-region: no-drag;
}

/* Every icon button in the header is a rounded square, the same as the rail links below. */
.sidebar-chrome-preview {
  --sb-chrome-btn: 34px;

  .sidebar-chrome-toggle,
  :deep(.v-btn--icon) {
    width: var(--sb-chrome-btn) !important;
    height: var(--sb-chrome-btn) !important;
    min-width: var(--sb-chrome-btn) !important;
    border-radius: var(--sb-radius) !important;
    color: rgba(var(--v-theme-on-surface), 0.78);
    box-shadow: none;
    transition: background-color 0.12s ease, color 0.12s ease;

    &:hover {
      color: rgb(var(--v-theme-on-surface));
    }

    .v-icon {
      font-size: 20px;
    }
  }
}

.sidebar-chrome-actions {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  -webkit-app-region: no-drag;

  :deep(> div) {
    gap: 2px;
  }

  :deep(.v-btn) {
    box-shadow: none;
    margin: 0 !important;
  }

  &:empty {
    display: none;
  }
}

.sidebar-chrome-preview__utilities {
  flex: 1 1 auto;
  min-width: 0;

  :deep(> div) {
    width: 100%;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
  }

  :deep(.v-btn) {
    height: 34px;
    min-width: 34px;
    box-shadow: none;
    border-radius: var(--sb-radius);
    margin: 0 !important;
  }

  :deep(.v-btn--icon) {
    width: 34px;
    flex-shrink: 0;
  }

  :deep(.app-header__search) {
    flex: 1 1 80px;
    margin: 0 !important;

    > .v-btn {
      width: 100%;
      justify-content: flex-start;
      padding-inline: 10px;
      background: var(--sb-hover);
    }
  }
}

/* Collapsed: one column of square icon buttons, the same as the rail links below. */
.sidebar-browser--rail .sidebar-chrome-preview {
  --sb-chrome-btn: 40px;

  padding: 8px 0;

  &--titlebar {
    padding-top: 0;
  }

  .sidebar-chrome-row {
    flex-direction: column;
    gap: 2px;
  }

  .sidebar-chrome-actions :deep(> div) {
    flex-direction: column;
    gap: 2px;
  }

  .sidebar-chrome-preview__utilities {
    flex: none;

    :deep(> div) {
      width: auto;
      flex-direction: column;
      flex-wrap: nowrap;
      gap: 2px;
    }

    /* The trial reminder has no room in the rail; the lock button keeps the paywall reachable. */
    :deep(.v-chip) {
      display: none;
    }

    /* Search shrinks to its magnifier; the label stays for screen readers. */
    :deep(.app-header__search) {
      flex: none;

      > .v-btn {
        width: var(--sb-chrome-btn);
        min-width: var(--sb-chrome-btn);
        height: var(--sb-chrome-btn);
        padding: 0;
        justify-content: center;
        border-radius: var(--sb-radius);
        background: transparent;
        color: rgba(var(--v-theme-on-surface), 0.78);
      }

      > .v-btn .v-icon {
        font-size: 20px;
      }

      > .v-btn .v-btn__content > span {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }

      > .v-btn .v-btn__append {
        display: none;
      }

      > .v-btn .v-icon--start {
        margin-inline: 0;
      }
    }
  }

  /* The rail is narrower than the traffic lights: keep the row as a drag strip only. */
  .sidebar-chrome-titlebar {
    padding-inline-start: 0;
  }
}

.sidebar-browser__rail {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  height: 100%;
  padding: 10px 0;
  box-sizing: border-box;
  overflow-y: auto;
  scrollbar-width: none;

  &::-webkit-scrollbar {
    display: none;
  }
}

.sidebar-browser__rail-spacer {
  flex: 1 1 auto;
  min-height: 8px;
}

.sidebar-browser__rail-btn {
  position: relative;
  flex-shrink: 0;
  width: 40px !important;
  height: 40px !important;
  min-width: 40px !important;
  border-radius: var(--sb-radius) !important;
  opacity: 0.78;
  /* Hover shows at once, like the list rows (see .v-list-item in app.scss). */
  transition: none;

  :deep(.v-btn__overlay) {
    transition: none;
  }

  &:hover {
    opacity: 1;
  }

  /* Neutralise Vuetify's own router-active overlay; we draw our own state. */
  &.v-btn--active :deep(.v-btn__overlay) {
    opacity: 0;
  }

  &--active {
    opacity: 1;
    color: var(--sb-active-fg) !important;
    background: var(--sb-active-bg);
  }

  &--muted {
    opacity: 0.55;
  }
}

.sidebar-browser__rail-divider {
  width: 24px;
  height: 1px;
  margin: 6px 0;
  background: rgba(var(--v-theme-on-surface), 0.1);
  flex-shrink: 0;
}

/* ---------- Expanded ---------- */

.sidebar-browser__expanded {
  display: flex;
  flex-direction: column;
  flex: 1 1 0;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  /* Keep section paint in one layer so vibrancy cannot double-composite labels. */
  isolation: isolate;
}

.sidebar-browser__group--library {
  flex: 0 1 auto;
  max-height: 50%;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  /* The first section header lines up with the top of the page's control deck. */
  padding: 8px 8px 6px;
  border-bottom: 1px solid var(--sb-border);
  scrollbar-width: thin;
}

.sidebar-browser__more {
  flex: 0 0 auto;
  padding: 4px 8px 8px;

  > .sidebar-section {
    margin-bottom: 4px;
  }
}

/* Open tabs: up to 40% of the height, the list scrolls inside. */
.sidebar-browser__tabs {
  display: flex;
  flex-direction: column;
  flex: 0 1 auto;
  max-height: 40%;
  min-height: 0;
  overflow: hidden;
  padding: 4px 8px 6px;
  border-bottom: 1px solid var(--sb-border);

  > .sidebar-section {
    flex-shrink: 0;
  }
}

/* Tags take the remaining height; only the tag tree scrolls, Library stays put.
   Do not use the legacy .scrollable/.scrollable-child absolute inset hack here —
   that painted the tag tree over Library/Tabs when the flex height chain broke. */
.sidebar-browser__tags {
  display: flex;
  flex-direction: column;
  flex: 1 1 0;
  min-height: 0;
  overflow: hidden;
  padding-top: 4px;

  > .sidebar-section {
    flex-shrink: 0;
    padding-inline: 10px 8px;
    margin-bottom: 4px;
  }
}

.sidebar-browser__tags--closed {
  flex: 0 0 auto;
  overflow: visible;
}

.sidebar-browser__scroll {
  flex: 1 1 0;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
}

/* Section header: chevron + small caps label, actions fade in on hover */

.sidebar-section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 4px;
  min-height: 32px;
  padding-inline: 2px 0;

  &:hover .sidebar-section__actions,
  &:focus-within .sidebar-section__actions {
    opacity: 1;
  }
}

.sidebar-section__toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  height: 26px;
  padding: 0 8px 0 4px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: inherit;
  cursor: pointer;

  &:hover:not(.sidebar-section__toggle--static) {
    background: var(--sb-hover);

    .sidebar-section__label,
    .sidebar-section__chevron {
      opacity: 0.9;
    }
  }

  &--static {
    cursor: default;
  }
}

.sidebar-section__label {
  font-size: 0.6875rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  opacity: 0.55;
}

.sidebar-section__chevron {
  opacity: 0.45;
  transition: transform 0.18s ease;

  &--closed {
    transform: rotate(-90deg);
  }

  &--placeholder {
    visibility: hidden;
  }
}

.sidebar-section__actions {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  gap: 4px;
  opacity: 0.6;
  transition: opacity 0.15s ease;

  &--pinned {
    opacity: 1;
  }

  :deep(.v-btn) {
    border-radius: 7px;
  }
}

/* Library list */

.sidebar-browser__nav {
  padding: 2px 0 0 !important;
  background: transparent !important;

  :deep(.v-list-item) {
    min-height: 36px !important;
    /* Kill Vuetify .v-list--nav's margin-top: 4px so gaps match footer/tags (2px). */
    margin-top: 0 !important;
    margin-bottom: 2px !important;
    padding-inline: 10px 10px !important;
    border-radius: var(--sb-radius) !important;
  }

  :deep(.v-list-item:last-child) {
    margin-bottom: 0 !important;
  }

  :deep(.v-list-item__prepend) {
    width: 32px;

    > .v-icon {
      opacity: 0.72;
    }
  }

  :deep(.v-list-item__spacer) {
    width: 0;
  }

  :deep(.v-list-item-title) {
    font-size: 0.875rem;
    font-weight: 500;
    letter-spacing: 0;
  }

  :deep(.v-list-item--active) {
    .v-list-item__overlay {
      opacity: 0.12;
    }

    .v-list-item__prepend > .v-icon {
      opacity: 1;
    }

    .v-list-item-title {
      font-weight: 600;
    }
  }
}

.sidebar-browser__nav-count {
  display: inline-block;
  min-width: 22px;
  padding: 2px 7px;
  border-radius: 999px;
  background: rgba(var(--v-theme-on-surface), 0.06);
  font-size: 0.6875rem;
  font-weight: 600;
  line-height: 1.3;
  text-align: center;
  font-variant-numeric: tabular-nums;
  color: rgba(var(--v-theme-on-surface), 0.6);

  .v-list-item--active & {
    background: rgba(var(--v-theme-primary), 0.16);
    color: inherit;
  }
}

.sidebar-browser__library-item--hidden {
  opacity: 0.5;
}

.sidebar-browser__library-item--editing {
  :deep(.v-list-item__prepend) {
    width: auto;
    column-gap: 2px;
    margin-inline-end: 10px;
  }

  :deep(.v-list-item__append) {
    margin-inline-start: 4px;
  }
}

.sidebar-browser__library-drag {
  flex-shrink: 0;
  cursor: grab;
  margin-inline-end: 2px;
}

.sidebar-browser__library-visibility {
  /* Keep the edit action within the normal row's content height, including list padding. */
  width: 24px !important;
  height: 24px !important;
  margin-block: -4px;
}

.sidebar-browser__library-ghost {
  opacity: 0.55;
}

/* Tags */

.sidebar-browser__tags-panel {
  padding: 0 8px 8px;
}

/* ---------- Footer ---------- */

.sidebar-browser__footer {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex-shrink: 0;
  padding: 8px;
  border-top: 1px solid var(--sb-border);
}

.sidebar-browser__rail-dots {
  position: absolute;
  top: 4px;
  right: 4px;
  display: inline-flex;
  gap: 2px;
  pointer-events: none;
}

.sidebar-browser__rail-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  box-shadow: 0 0 0 1.5px rgb(var(--v-theme-surface));

  &--new {
    background: rgb(var(--v-theme-success));
  }

  &--lost {
    background: rgb(var(--v-theme-error));
  }
}

.sidebar-browser__footer-row {
  display: flex;
  align-items: center;
  gap: 2px;
}

/* Inbox and Trash are full rows above Settings, like the navigation links. */
.sidebar-browser__footer-main.sidebar-browser__footer-item {
  flex: 0 0 auto;
  width: 100%;
  border: 0;
  background: none;
  font: inherit;
  font-size: 0.875rem;
  font-weight: 500;
  text-align: left;
  cursor: pointer;

  &:disabled {
    cursor: default;
    opacity: 0.6;
  }
}

.sidebar-browser__inbox--attention .v-icon:first-child {
  opacity: 1;
}

.sidebar-browser__inbox-counts {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  margin-left: auto;
  flex-shrink: 0;
}

.sidebar-browser__inbox-pill {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 20px;
  padding: 0 7px 0 5px;
  border-radius: 999px;
  font-size: 0.72rem;
  font-weight: 600;
  line-height: 1;
  font-variant-numeric: tabular-nums;

  .v-icon {
    opacity: 0.9 !important;
  }

  &--new {
    color: rgb(var(--v-theme-success));
    background: rgba(var(--v-theme-success), 0.14);
  }

  &--lost {
    color: rgb(var(--v-theme-error));
    background: rgba(var(--v-theme-error), 0.14);
  }
}

.sidebar-browser__footer-main {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: 1 1 auto;
  min-width: 0;
  height: 36px;
  padding: 0 10px;
  border-radius: var(--sb-radius);
  color: inherit;
  text-decoration: none;
  font-size: 0.875rem;
  font-weight: 500;

  .v-icon {
    opacity: 0.72;
  }

  &:hover {
    background: var(--sb-hover);
  }

  &--active {
    background: var(--sb-active-bg);
    color: var(--sb-active-fg);
    font-weight: 600;

    .v-icon {
      opacity: 1;
    }
  }
}

.sidebar-browser__footer-label {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.sidebar-browser__footer-btn {
  flex-shrink: 0;
  width: 36px !important;
  height: 36px !important;
  border-radius: var(--sb-radius) !important;
  opacity: 0.72;
  transition: none;

  :deep(.v-btn__overlay) {
    transition: none;
  }

  &:hover {
    opacity: 1;
  }
}
</style>

<style scoped lang="scss">
/* Invisible, just under the peeking sidebar (z-index 1010), above the page and its header. */
.sidebar-peek-edge {
  position: fixed;
  top: 0;
  bottom: 0;
  left: 0;
  z-index: 1009;
  background: transparent;
}
</style>
