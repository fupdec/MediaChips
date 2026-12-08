<template>
  <div class="sidebar-tabs__scroll">
    <v-list
      nav
      density="compact"
      class="sidebar-tabs__list"
    >
      <Draggable
        v-model="tabs"
        item-key="id"
        :animation="200"
        group="sidebar-tabs"
        ghost-class="sidebar-tabs__ghost"
        @start="startDrag"
        @end="endDrag"
      >
        <template #item="{ element, index }">
          <v-list-item
            :to="getTabUrl(element)"
            :active="isTabActive(element.id)"
            :ripple="false"
            color="primary"
            link
            class="sidebar-tabs__item"
            :class="{
              'sidebar-tabs__item--dragged': draggedTabIndex === index,
              'sidebar-tabs__item--enter': isNewlyAddedTab(element.id),
            }"
            :title="element.name"
            @click.middle.prevent="closeTab($event, element.id)"
            @contextmenu.prevent.stop="showContextMenu($event, element.id, index, true)"
            @animationend="onTabEnterEnd(element.id)"
          >
            <template #prepend>
              <img
                v-if="getTabAvatar(element)"
                :src="getTabAvatar(element)!"
                class="sidebar-tabs__avatar"
                alt=""
                draggable="false"
                @error="onAvatarError(element)"
              >
              <span
                v-else-if="showTabInitials(element)"
                class="sidebar-tabs__initials"
                aria-hidden="true"
              >{{ getInitials(element.name) }}</span>
              <v-icon
                v-else
                size="20"
                :icon="`mdi-${element.icon}`"
              />
            </template>
            <template #append>
              <v-btn
                icon
                size="x-small"
                variant="text"
                class="sidebar-tabs__close"
                :aria-label="t('tabs.close_tab')"
                @click.prevent.stop="closeTab($event, element.id)"
              >
                <v-icon size="14">mdi-close</v-icon>
              </v-btn>
            </template>
          </v-list-item>
        </template>
      </Draggable>
    </v-list>
  </div>
</template>

<script setup lang="ts">
import {defineAsyncComponent} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppTabs} from '@/composable/useAppTabs'

const Draggable = defineAsyncComponent(() => import('vuedraggable'))

const {t} = useI18n()

const {
  tabs,
  draggedTabIndex,
  getTabUrl,
  getTabAvatar,
  showTabInitials,
  getInitials,
  onAvatarError,
  isNewlyAddedTab,
  onTabEnterEnd,
  isTabActive,
  startDrag,
  endDrag,
  closeTab,
  showContextMenu,
} = useAppTabs()

</script>

<style scoped lang="scss">
/* The section around this list (header, height) is SideBarBrowser's; the list mirrors its Library list. */
.sidebar-tabs__scroll {
  min-height: 0;
  overflow-y: auto;
  scrollbar-width: thin;
}

.sidebar-tabs__list {
  padding: 2px 0 0 !important;
  background: transparent !important;

  :deep(.v-list-item) {
    /* Same row height and 2px gaps as the Library list above. */
    min-height: 36px !important;
    margin-top: 0 !important;
    margin-bottom: 2px !important;
    padding-inline: 10px 6px !important;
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

/* The close cross shows on hover and on the open tab, like the header tabs. */
.sidebar-tabs__close {
  /* Smaller than the 28px x-small button and pulled out of the flow height, so the row stays as
     tall as a Library row (whose count pill is ~20px). */
  width: 24px !important;
  height: 24px !important;
  margin-block: -4px;
  opacity: 0;
  transition: opacity 0.12s ease;

  .sidebar-tabs__item:hover &,
  .sidebar-tabs__item:focus-within &,
  .v-list-item--active & {
    opacity: 0.7;
  }

  &:hover {
    opacity: 1 !important;
  }
}

.sidebar-tabs__avatar,
.sidebar-tabs__initials {
  width: 20px;
  height: 20px;
  border-radius: 50%;
  flex: 0 0 auto;
}

.sidebar-tabs__avatar {
  object-fit: cover;
  /* Portraits keep the face in the circle. */
  object-position: top center;
}

/* Mirrors the tag card without a photo (.tag-thumb-placeholder in item.scss): soft tile, tinted initials. */
.sidebar-tabs__initials {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.02em;
  line-height: 1;
  color: rgba(var(--v-theme-primary), 0.8);
  background:
    radial-gradient(circle at 30% 20%, rgba(var(--v-theme-primary), 0.14), transparent 60%),
    rgba(var(--v-theme-on-surface), 0.1);
  user-select: none;
}

.sidebar-tabs__ghost {
  opacity: 0.6;
}

.sidebar-tabs__item--dragged * {
  opacity: 0;
}

.sidebar-tabs__item--enter {
  animation: sidebar-tab-enter 0.28s ease-out;
}

@keyframes sidebar-tab-enter {
  from {
    opacity: 0;
    transform: translateY(-6px);
  }

  to {
    opacity: 1;
    transform: translateY(0);
  }
}
</style>
