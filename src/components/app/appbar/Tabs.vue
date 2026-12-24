<template>
  <v-tabs
    v-model="active"
    class="borders app-navigation-tabs"
    :data-feature-hint="featureHint ? 'tabs-in-sidebar' : undefined"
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
            :aria-label="`${$t('tabs.close_tab')}: ${element.name}`"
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
import {ref, watch, onMounted, defineAsyncComponent, nextTick} from 'vue'
import {useRoute} from 'vue-router'
import type { LocationQueryValue } from 'vue-router'
import {useAppTabs} from '@/composable/useAppTabs'

const Draggable = defineAsyncComponent(() => import('vuedraggable'))

/** Marks the row as the target of the "tabs in the sidebar" feature hint. */
const {featureHint = false} = defineProps<{featureHint?: boolean}>()

const route = useRoute()
const active = ref<LocationQueryValue | LocationQueryValue[] | null>(null)

const {
  tabs,
  draggedTabIndex: draggableTabIndex,
  getTabUrl,
  getTabAvatar,
  showTabInitials,
  getInitials,
  onAvatarError,
  isNewlyAddedTab,
  onTabEnterEnd,
  startDrag,
  endDrag,
  closeTab,
  showContextMenu,
} = useAppTabs()

const dragOptions = {
  animation: 200,
  group: 'tabs',
  ghostClass: 'ghost',
}

onMounted(() => {
  active.value = route.query.tabId ?? null
})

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
