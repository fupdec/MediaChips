<template>
  <v-tabs
    v-model="active"
    class="borders app-navigation-tabs"
    hide-slider
    show-arrows
    height="26"
    :scroll-to-active="false"
    :mandatory="true"
  >
    <!-- VTabs defaults to mandatory="force", which highlights the first tab whenever the route matches none. -->
    <!--
      v-slide-group treats the only child of its content (this draggable wrapper, not a tab) as the focused
      "item" and scrolls to its far end on every tab focus, and `scroll-to-active` indexes that wrapper's
      children wrongly. Both made the row jump right under a click / drag start, so the focus event is not
      allowed to bubble into the slide group and active-tab scrolling is done by hand (see scrollActiveIntoView).
    -->
    <Draggable
      v-model="tabs"
      item-key="id"
      class="tabs-draggable"
      v-bind="dragOptions"
      @focusin.stop
      @start="startDrag"
      @end="endDrag"
    >
      <template #item="{ element, index }">
        <v-tab
          :value="element.id"
          :to="getTabUrl(element)"
          @click.middle.prevent="closeTab($event, element.id)"
          @contextmenu.prevent.stop="showContextMenu($event, element.id, index)"
          @animationend="onTabEnterEnd(element.id)"
          :ripple="false"
          :key="element.id"
          :id="element.id"
          :class="{
            'dragged': draggableTabIndex === index,
            'tab-enter': isNewlyAddedTab(element.id),
          }"
          exact
        >
          <div class="tab-name" :title="element.name">
            <img
              v-if="getTabAvatar(element)"
              :src="getTabAvatar(element)!"
              class="tab-avatar"
              alt=""
              draggable="false"
              @error="onAvatarError(element)"
            >
            <span
              v-else-if="showTabInitials(element)"
              class="tab-initials"
              aria-hidden="true"
            >{{ getInitials(element.name) }}</span>
            <span v-else class="tab-icon">
              <v-icon size="14">{{ `mdi-${element.icon}` }}</v-icon>
            </span>
            <span class="tab-title">{{ element.name }}</span>
          </div>
          <v-btn
            @click="closeTab($event, element.id)"
            :ripple="false"
            class="close-btn"
            icon
          >
            <v-icon size="14">mdi-close</v-icon>
          </v-btn>
        </v-tab>
      </template>
    </Draggable>
  </v-tabs>
</template>

<script setup lang="ts">
import {ref, watch, onMounted, computed, defineAsyncComponent, nextTick} from 'vue'
import {useAppStore} from '@/stores/app'
import {useContextMenu} from '@/stores/contextMenu'
import {useDialogsStore} from '@/stores/dialogs'
import {useRouter, useRoute} from 'vue-router'
import {typedApi} from '@/services/typedApi'
import orderBy from 'lodash/orderBy'
import {reloadTabsCatalog} from '@/composable/appCatalogs'
import {useI18n} from 'vue-i18n'
import {getTabUrl} from '@/services/routeService'
import type { Tab } from '@/types/stores'
import type { LocationQueryValue } from 'vue-router'
import {resolveTagThumbDisplayUrl} from '@/utils/thumbSource'
import {tagCardMenuFields} from '@/components/app/contextMenuDetail'

const Draggable = defineAsyncComponent(() => import('vuedraggable'))

const router = useRouter()
const route = useRoute()
const contextMenuStore = useContextMenu()
const dialogsStore = useDialogsStore()
const {t} = useI18n()

const tabs = ref<Tab[]>([])
const active = ref<LocationQueryValue | LocationQueryValue[] | null>(null)
const drag = ref(false)
const draggableTabIndex = ref<number | null>(null)
const knownTabIds = ref(new Set<number>())
const newlyAddedTabIds = ref(new Set<number>())

const tabsStore = computed(() => useAppStore().tabs)

// Tag tabs show the tag image instead of the shared category icon so tabs of one category stay distinguishable.
// Image types are tried in order (avatar, then main); a 404 moves on to the next one. With no image left the
// tab shows the tag's initials. When the user picked an icon for the tab, that icon is always shown.
const TAB_IMAGE_TYPES = ['avatar', 'main'] as const
const failedTabImages = ref(new Set<string>())
const failedKey = (tabId: number | string | undefined, type: string) => `${tabId}:${type}`

/** Tag tab that still uses its category's icon, i.e. the user did not pick an icon of their own. */
const isAutoImageTab = (tab: Tab): boolean => {
  const metaId = Number(tab.metaId)
  if (!Number(tab.tagId) || !metaId || !useAppStore().dbPath) return false
  // A tab is created with its category's icon, so a different icon means the user picked one on purpose.
  const metaIcon = useAppStore().meta.find((entry) => entry.id === metaId)?.icon
  return !(tab.icon && metaIcon && tab.icon !== metaIcon)
}

const nextImageType = (tab: Tab) =>
  TAB_IMAGE_TYPES.find((candidate) => !failedTabImages.value.has(failedKey(tab.id, candidate)))

const getTabAvatar = (tab: Tab): string | null => {
  if (!isAutoImageTab(tab)) return null
  const type = nextImageType(tab)
  if (!type) return null
  return resolveTagThumbDisplayUrl({
    dbPath: useAppStore().dbPath,
    metaId: Number(tab.metaId),
    tagId: Number(tab.tagId),
    type,
  })
}

const showTabInitials = (tab: Tab): boolean => isAutoImageTab(tab) && !nextImageType(tab) && getInitials(tab.name).length > 0

/** Same rule as the tag card placeholder: first + last word initials, or two letters of a single word. */
const getInitials = (name: unknown): string => {
  const words = String(name ?? '').trim().split(/\s+/).filter(Boolean)
  const letters = words.length > 1
    ? [words[0], words[words.length - 1]].map((word) => Array.from(word)[0])
    : Array.from(words[0] ?? '').slice(0, 2)
  return letters.join('').toUpperCase()
}

const onAvatarError = (tab: Tab) => {
  if (tab.id == null) return
  const type = nextImageType(tab)
  if (!type) return
  failedTabImages.value = new Set(failedTabImages.value).add(failedKey(tab.id, type))
}

const dragOptions = {
  animation: 200,
  group: 'tabs',
  ghostClass: 'ghost',
}

const syncTabs = (storeTabs: Tab[], trackNew = false) => {
  const nextTabs = orderBy([...storeTabs], 'order')
  const nextIds = new Set(
    nextTabs
      .map((tab) => tab.id)
      .filter((id): id is number => id != null),
  )

  if (trackNew) {
    const addedIds = [...newlyAddedTabIds.value]
    for (const id of nextIds) {
      if (!knownTabIds.value.has(id)) {
        addedIds.push(id)
      }
    }
    newlyAddedTabIds.value = new Set(addedIds)
  }

  knownTabIds.value = nextIds
  tabs.value = nextTabs
}

const isNewlyAddedTab = (tabId: number | string | null | undefined): boolean => {
  return tabId != null && newlyAddedTabIds.value.has(Number(tabId))
}

const onTabEnterEnd = (tabId: number | string | null | undefined): void => {
  if (tabId == null) return
  const nextIds = new Set(newlyAddedTabIds.value)
  nextIds.delete(Number(tabId))
  newlyAddedTabIds.value = nextIds
}

onMounted(() => {
  syncTabs(tabsStore.value)
  active.value = route.query.tabId ?? null
})

watch(
  () => tabsStore.value,
  (val) => {
    syncTabs(val, true)
  },
)

// Replaces v-slide-group's scroll-to-active (disabled above): only moves the row when the tab is clipped.
const scrollActiveIntoView = (id: unknown) => {
  if (id == null) return
  void nextTick(() => {
    document.getElementById(String(id))?.scrollIntoView({block: 'nearest', inline: 'nearest'})
  })
}

watch(
  () => route.query.tabId,
  (id) => {
    active.value = id
    scrollActiveIntoView(id)
  }
)

function startDrag(tab: { oldIndex: number }) {
  draggableTabIndex.value = tab.oldIndex
  drag.value = true
}

const deleteTabs = async (tabsToDelete: Tab[]) => {
  for (const tab of tabsToDelete) {
    if (tab.id != null) {
      await typedApi.deleteTab(Number(tab.id))
    }
  }

  void reloadTabsCatalog()
}

const closeTab = async (e: Event, tabId: number | string) => {
  e.preventDefault()

  if (route.query.tabId == tabId) {
    router.push('/')
  }
  await typedApi.deleteTab(Number(tabId))
  void reloadTabsCatalog()
}

const editTab = (index: number) => {
  const tab = tabs.value[index]
  dialogsStore.editTab(tab)
}

const endDrag = async () => {
  draggableTabIndex.value = null
  
  drag.value = false
  const tabsWithOrder = tabs.value.map((tab, index) => ({
    id: tab.id,
    order: index
  }))

  try {
    const updatePromises = tabsWithOrder
      .filter((tab): tab is { id: number; order: number } => tab.id != null)
      .map((tab) => typedApi.updateTab(tab.id, tab))

    await Promise.all(updatePromises)
    void reloadTabsCatalog()
  } catch (error) {
    console.error('Error reordering tabs:', error)
  }
}

const closeTabsOnRight = async (index: number) => {
  if (index < -1) return

  // tab ids are numbers while the route query holds strings, so compare as strings
  const indexCurrent = tabs.value.findIndex(tab => String(tab.id) === String(route.query.tabId))
  if (indexCurrent > index) {
    changeRoute(index)
  }

  const tabsToClose = tabs.value.slice(index + 1)
  await deleteTabs(tabsToClose)
}

const closeTabsOther = async (tabId: number | string, index: number) => {
  const tabsToClose = tabs.value.filter(tab => tab.id !== tabId)

  if (route.query.tabId && String(route.query.tabId) !== String(tabId)) {
    changeRoute(index)
  }

  await deleteTabs(tabsToClose)
}

const closeTabsAll = async () => {
  if (route.query.tabId) {
    router.push('/')
  }

  await deleteTabs(tabs.value)
}

const changeRoute = (tabIndex: number) => {
  const tab = tabs.value[tabIndex]
  if (tab) {
    const url = getTabUrl({ ...tab, url: tab.url ?? '/' })
    router.push(url)
  }
}

const showContextMenu = (e: MouseEvent, tabId: number | string, index: number) => {
  e.preventDefault()
  // A tag tab shows that tag's card next to its menu, grown out of the tab.
  const tab = tabs.value[index]
  const tagCard = tab ? tagCardMenuFields(e, {id: tab.tagId, metaId: tab.metaId, name: tab.name}) : {}

  const contextMenu = [
    {
      name: t('tabs.edit_tab'),
      type: 'item',
      icon: 'pencil',
      action: () => {
        editTab(index)
      },
    },
    {type: 'divider'},
    {
      name: t('tabs.close_tab'),
      type: 'item',
      icon: 'close',
      action: () => {
        closeTab(e, tabId)
      },
    },
    {
      name: t('tabs.close_tabs_right'),
      type: 'item',
      icon: 'format-horizontal-align-right',
      action: () => {
        closeTabsOnRight(index)
      },
      disabled: tabs.value.length - 1 == index,
    },
    {
      name: t('tabs.close_other_tabs'),
      type: 'item',
      icon: 'swap-horizontal',
      action: () => {
        closeTabsOther(tabId, index)
      },
      disabled: tabs.value.length == 1,
    },
    {
      name: t('tabs.close_all_tabs'),
      type: 'item',
      icon: 'table-row-remove',
      action: () => {
        closeTabsAll()
      },
    },
  ]

  contextMenuStore.showContextMenu({
    x: e.clientX,
    y: e.clientY,
    content: contextMenu,
    ...tagCard,
  })
}
</script>

<style scoped>
.tabs-draggable {
  display: flex;
}

.dragged {
  * {
    opacity: 0;
  }
}

.tab-name {
  display: flex;
  align-items: center;
}

.tab-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Icon on a theme-surface disc with a primary glyph: readable on both the light and the dark bar. */
.tab-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  margin-right: 5px;
  border-radius: 50%;
  color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-surface), 0.45);
  flex: 0 0 auto;
}

/* Mirrors the tag card without a photo (.tag-thumb-placeholder in item.scss): soft tile, tinted initials. */
.tab-initials {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  margin-right: 5px;
  border-radius: 50%;
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.02em;
  line-height: 1;
  color: rgba(var(--v-theme-primary), 0.8);
  background:
    radial-gradient(circle at 30% 20%, rgba(var(--v-theme-primary), 0.14), transparent 60%),
    rgba(var(--v-theme-on-surface), 0.1);
  user-select: none;
  flex: 0 0 auto;
}

.tab-avatar {
  width: 20px;
  height: 20px;
  margin-right: 5px;
  border-radius: 50%;
  object-fit: cover;
  /* Portraits keep the face in the circle. */
  object-position: top center;
  flex: 0 0 auto;
}

:deep(.tab-enter) {
  animation: tab-enter 0.28s ease-out;
}

@keyframes tab-enter {
  from {
    opacity: 0;
    transform: translateX(-10px) scale(0.96);
  }

  to {
    opacity: 1;
    transform: translateX(0) scale(1);
  }
}
</style>
