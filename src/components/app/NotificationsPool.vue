<template>
  <div
    class="notifications-pool"
    :class="{
      'notifications-pool--review': reviewStore.active,
      'notifications-pool--quiet': quiet,
      'notifications-pool--micro': micro,
      'notifications-pool--bottom': atBottom,
    }"
    :style="atBottom ? {bottom: microBottom} : undefined"
  >
    <transition name="toast-slide" @before-leave="onBeforeLeave">
      <div
        v-if="taskSummaryItem"
        :key="taskSummaryItem.key"
        class="notifications-pool__item"
        :class="{'notifications-pool__item--expanded': expandedKey === taskSummaryItem.key}"
      >
        <NotificationIcon
          v-if="isCollapsed(taskSummaryItem.key)"
          @click="expandTaskSummary"
          :icon="taskSummaryItem.icon"
          :label="`${taskSummaryItem.title} · ${taskSummaryItem.text}`"
          color="secondary"
        />
        <div
          v-else
          ref="taskSummaryEl"
          tabindex="-1"
          class="task-summary"
          :class="swipeClass"
          :style="swipeStyle"
          @pointerdown="onSwipePointerDown"
        >
          <!-- Decoration that keeps the button look: not focusable and hidden from screen readers. -->
          <v-btn color="secondary" class="task-summary__icon" variant="tonal" icon tag="div" readonly aria-hidden="true">
            <v-icon :icon="`mdi-${taskSummaryItem.icon}`"></v-icon>
          </v-btn>

          <div class="task-summary__body">
            <div class="task-summary__title">{{ taskSummaryItem.title }}</div>
            <div class="task-summary__text">{{ taskSummaryItem.text }}</div>
            <div class="task-summary__actions">
              <v-btn
                @click="showAll"
                color="secondary"
                variant="text"
                size="small"
                class="task-summary__action"
              >
                <v-icon start>mdi-bell-outline</v-icon>
                {{ t('appbar.openNotificationsList') }}
              </v-btn>
            </div>
          </div>

          <v-btn
            v-tooltip:top="t('appbar.hideNotification')"
            @click="hideTaskSummary"
            :aria-label="t('appbar.hideNotification')"
            class="task-summary__hide-btn"
            variant="plain"
            icon
          >
            <v-icon>mdi-minus</v-icon>
          </v-btn>
        </div>
      </div>
    </transition>

    <transition-group
      name="toast-slide"
      tag="div"
      class="notifications-pool__stack"
      @before-leave="onBeforeLeave"
    >
      <div
        v-for="item in visibleNotificationPoolItems"
        :key="item.key"
        class="notifications-pool__item"
        :class="{'notifications-pool__item--expanded': expandedKey === item.key}"
      >
        <Notification
          @expand="expandedKey = item.key"
          :notification="item.notification"
          :micro="isCollapsed(item.key)"
          :keep-errors="panelShown"
        />
      </div>
    </transition-group>

    <v-btn
      v-if="micro && hiddenUnderCutCount > 0"
      v-tooltip:top="t('appbar.showAllNotifications', {count: hiddenUnderCutCount})"
      @click="showAll"
      :aria-label="t('appbar.showAllNotifications', {count: hiddenUnderCutCount})"
      class="notifications-pool__more"
      size="36"
      icon
    >
      +{{ hiddenUnderCutCount }}
    </v-btn>

    <div
      v-else-if="hiddenUnderCutCount > 0"
      class="notifications-pool__actions"
    >
      <v-btn
        @click="showAll"
        class="notifications-pool__action-btn notifications-pool__action-btn--primary"
        color="primary"
        variant="flat"
        rounded="lg"
        height="40"
      >
        <v-icon start>mdi-bell-outline</v-icon>
        {{ t('appbar.showAllNotifications', {count: hiddenUnderCutCount}) }}
      </v-btn>
      <v-btn
        @click="closeAll"
        class="notifications-pool__action-btn"
        color="secondary"
        variant="tonal"
        rounded="lg"
        height="40"
        width="40"
        icon
        :aria-label="t('appbar.closeAll')"
        :title="t('appbar.closeAll')"
      >
        <v-icon>mdi-notification-clear-all</v-icon>
      </v-btn>
      <v-btn
        @click="hideAll"
        class="notifications-pool__action-btn"
        color="secondary"
        variant="tonal"
        rounded="lg"
        height="40"
        width="40"
        icon
        :aria-label="t('appbar.hideAllNotifications')"
        :title="t('appbar.hideAllNotifications')"
      >
        <v-icon>mdi-minus</v-icon>
      </v-btn>
    </div>
  </div>
</template>

<script setup lang="ts">
import {computed, nextTick, onUnmounted, ref, watch, watchEffect} from 'vue'
import {useNotificationsStore} from '@/stores/notifications'
import {useReviewModeStore} from '@/stores/reviewMode'
import {useTasksStore} from '@/stores/tasks'
import {useI18n} from 'vue-i18n'
import {useDisplay} from 'vuetify'
import {appBarPanelShown} from '@/composable/appBarPanels'
import {useBrowserLayout} from '@/composable/useBrowserLayout'
import {useDialogPresence} from '@/composable/useDialogPresence'
import {useInspectorVisibility} from '@/composable/useInspectorVisibility'
import {useNavigationLayout} from '@/composable/useNavigationLayout'
import {useSwipeToDismiss} from '@/composable/useSwipeToDismiss'
import {isPlayerUiActive} from '@/utils/playerShellState'
import Notification from '@/components/app/Notification.vue'
import NotificationIcon from '@/components/app/NotificationIcon.vue'
import type {NotificationInput} from '@/services/notificationService'

type PoolNotification = NotificationInput & {id: number; timestamp?: number; title?: string}

interface PoolItemBase {
  key: string
}

interface TaskSummaryItem extends PoolItemBase {
  kind: 'task-summary'
  title: string
  text: string
  icon: string
}

interface NotificationPoolItem extends PoolItemBase {
  kind: 'notification'
  notification: PoolNotification
  timestamp: number
}

const notificationsStore = useNotificationsStore()
const tasksStore = useTasksStore()
const reviewStore = useReviewModeStore()
const {t} = useI18n()
const dialogOpen = useDialogPresence()
const {useBottomBar} = useNavigationLayout()
const {xs} = useDisplay()
const {showInspector} = useBrowserLayout()
const {inspectorOpen} = useInspectorVisibility()
const quiet = computed(() => dialogOpen.value || isPlayerUiActive.value)

/** Something covers the page, and any panel on it: the pool stays at the top, away from the bottom buttons. */
const pageCovered = computed(() => quiet.value || reviewStore.active)
/** The toasts lie over the open inspector, beside the panels. */
const overInspector = computed(() => showInspector.value && inspectorOpen.value)
/** A panel or a menu opened from the app bar needs the toasts' corner. */
const panelShown = computed(() => appBarPanelShown.value && !pageCovered.value && !overInspector.value)
/** Icons instead of toasts: next to such a panel, and always on a phone, where a toast covers the content. */
const micro = computed(() => panelShown.value || xs.value)
const atBottom = computed(() => micro.value && !pageCovered.value)
/** The one notification (or the task summary) opened from its icon. */
const expandedKey = ref<string | null>(null)
const isCollapsed = (key: string) => micro.value && expandedKey.value !== key

/** Above the bottom navigation and the floating dock. */
const microBottom = computed(() => (
  `calc(max(${useBottomBar.value ? 84 : 16}px, var(--floating-bottom-dock-reserve, 0px)) + env(safe-area-inset-bottom, 0px))`
))

const taskSummaryVisible = ref(false)
const knownTaskIds = ref(new Set<string>())
const taskSummaryTimer = ref<ReturnType<typeof setTimeout> | null>(null)
const taskSummaryEl = ref<HTMLElement | null>(null)

const TASK_SUMMARY_KEY = 'task-summary'

const hideTaskSummary = () => {
  taskSummaryVisible.value = false
  if (taskSummaryTimer.value) clearTimeout(taskSummaryTimer.value)
  taskSummaryTimer.value = null
  if (expandedKey.value === TASK_SUMMARY_KEY) expandedKey.value = null
}

const {
  swipeStyle,
  swipeClass,
  onPointerDown: onSwipePointerDown,
  bindWheel,
  unbindWheel,
  reset: resetSwipe,
} = useSwipeToDismiss(() => {
  hideTaskSummary()
})

const showTaskSummary = () => {
  // The open panel already lists every running task; the toast would cover it.
  if (notificationsStore.show) return
  resetSwipe()
  taskSummaryVisible.value = true
  if (taskSummaryTimer.value) clearTimeout(taskSummaryTimer.value)
  taskSummaryTimer.value = setTimeout(hideTaskSummary, 5000)
}

const expandTaskSummary = async (event: MouseEvent) => {
  expandedKey.value = TASK_SUMMARY_KEY
  showTaskSummary()
  await nextTick()
  // Activated by keyboard: the focused icon is gone.
  if (event.detail === 0) taskSummaryEl.value?.focus({preventScroll: true})
}

// While the notifications panel is open new events go straight into its list; toasts would cover it.
const notifications = computed(() => notificationsStore.show ? [] : notificationsStore.getNotifications.filter(notification =>
  !(tasksStore.mediaAdding.dialogProcess && notification.scope === 'media-adding'),
))
const tasks = computed(() => tasksStore.list)
const summaryTasks = computed(() => tasks.value.filter(task =>
  !(tasksStore.mediaAdding.dialogProcess && task.id === tasksStore.mediaAdding.notificationTaskId),
))

const SUMMARY_NAMED_TASKS = 3

/** Names the process (not just "a process") so the toast says what is actually running. */
const taskSummaryItem = computed((): TaskSummaryItem | null => {
  if (!taskSummaryVisible.value || notificationsStore.show || summaryTasks.value.length === 0) return null
  const list = summaryTasks.value
  if (list.length === 1) {
    const [task] = list
    return {
      kind: 'task-summary',
      key: TASK_SUMMARY_KEY,
      title: task.title || t('appbar.processStarted'),
      text: task.subtitle
        ? `${t('appbar.processStarted')} · ${task.subtitle}`
        : t('appbar.processStarted'),
      icon: task.icon || 'progress-clock',
    }
  }
  const names = list.map(task => task.title).filter((name): name is string => Boolean(name))
  const shown = names.slice(0, SUMMARY_NAMED_TASKS)
  const more = list.length - shown.length
  return {
    kind: 'task-summary',
    key: TASK_SUMMARY_KEY,
    title: t('appbar.activeProcessesTitle', {count: list.length}),
    text: shown.length
      ? [...shown, ...(more > 0 ? [t('appbar.activeProcessesMore', {count: more})] : [])].join(' · ')
      : t('appbar.activeProcessesCount', {count: list.length}),
    icon: 'progress-clock',
  }
})

const notificationPoolItems = computed((): NotificationPoolItem[] =>
  notifications.value.map(notification => ({
    kind: 'notification' as const,
    key: `notification-${notification.id}`,
    notification: notification as PoolNotification,
    timestamp: notification.timestamp || 0,
  })),
)

/** Pool slots, the task summary counts as one. Icons are small, so more of them fit in a row. */
const maxPoolItems = computed(() => micro.value ? 4 : 2)

const visibleNotificationPoolItems = computed((): NotificationPoolItem[] => {
  const maxNotifications = maxPoolItems.value - (taskSummaryItem.value ? 1 : 0)
  const items = notificationPoolItems.value
  if (!micro.value) return items.slice(0, maxNotifications)
  // Neither the expanded notification nor an error may drop behind the "+N" button.
  const rank = (item: NotificationPoolItem) => (
    item.key === expandedKey.value ? 0 : item.notification.type === 'error' ? 1 : 2
  )
  const shown = new Set([...items].sort((a, b) => rank(a) - rank(b)).slice(0, maxNotifications))
  return items.filter(item => shown.has(item))
})

const poolItemsCount = computed(() => (
  (taskSummaryItem.value ? 1 : 0) + notificationPoolItems.value.length
))

const hiddenUnderCutCount = computed(() => Math.max(0, poolItemsCount.value - maxPoolItems.value))

const showAll = () => {
  hideTaskSummary()
  // Open the panel without archiving live toasts — they pause in the pool and resume on close.
  notificationsStore.show = true
}

const hideAll = () => {
  hideTaskSummary()
  notificationsStore.hideAllNotifications()
}

const closeAll = () => {
  hideTaskSummary()
  notificationsStore.closeAllNotifications()
}

/** Pin leave geometry before the item leaves flow — otherwise the stack
 *  collapses (`width: fit-content`) and `max-width: 100%` squeezes the card
 *  into a leftover strip on the left. */
const onBeforeLeave = (el: Element) => {
  const node = el as HTMLElement
  const top = node.offsetTop
  const left = node.offsetLeft
  const width = node.offsetWidth
  const height = node.offsetHeight
  node.style.position = 'absolute'
  node.style.top = `${top}px`
  node.style.left = `${left}px`
  node.style.right = 'auto'
  node.style.width = `${width}px`
  node.style.maxWidth = `${width}px`
  node.style.height = `${height}px`
  node.style.margin = '0'
}

// The process window already shows this run's progress and result. Keep its
// notifications in the list without replaying them over the picker on close.
watch(
  () => [tasksStore.mediaAdding.dialogProcess, notificationsStore.notifications.length] as const,
  ([visible]) => {
    if (!visible) return
    for (const notification of notificationsStore.notifications) {
      if (notification.scope === 'media-adding' && !notification.hidden) notificationsStore.hideNotification(notification.id)
    }
  },
  {immediate: true, flush: 'sync'},
)

watch([micro, panelShown], () => { expandedKey.value = null })

// Room under a full-height panel (control-deck.scss), so that the icons do not lie on its last row.
const MICRO_SPACE_VAR = '--notifications-micro-space'
watchEffect(() => {
  const {style} = document.documentElement
  if (atBottom.value && poolItemsCount.value > 0) style.setProperty(MICRO_SPACE_VAR, `calc(${microBottom.value} + 44px)`)
  else style.removeProperty(MICRO_SPACE_VAR)
})

watch(taskSummaryEl, (el) => {
  if (el) bindWheel(el)
  else unbindWheel()
})

watch(taskSummaryVisible, async (visible) => {
  if (!visible) {
    unbindWheel()
    return
  }
  await nextTick()
  if (taskSummaryEl.value) {
    bindWheel(taskSummaryEl.value)
  }
})

watch(
  () => tasks.value.map(task => task.id),
  (ids) => {
    const previous = knownTaskIds.value
    const hasNewTask = ids.some(id => !previous.has(id))
    knownTaskIds.value = new Set(ids)

    if (ids.length === 0) {
      hideTaskSummary()
      return
    }

    if (hasNewTask) {
      showTaskSummary()
    }
  },
  {immediate: true},
)

watch(
  () => notificationsStore.show,
  (show) => {
    if (show) hideTaskSummary()
  },
)

onUnmounted(() => {
  document.documentElement.style.removeProperty(MICRO_SPACE_VAR)
  if (taskSummaryTimer.value) clearTimeout(taskSummaryTimer.value)
})
</script>

<style scoped lang="scss">
@use "../../assets/styles/notification-card" as card;

// Keep timers running so dismissed overlays do not replay stale messages.
.notifications-pool--quiet :deep(:is(.notification:not([data-critical]), .notification-icon:not([data-critical]), .task-summary, .notifications-pool__actions, .notifications-pool__more)) {
  display: none !important;
}

.notifications-pool {
  --toast-width: 370px;

  display: flex;
  flex-direction: column;
  align-items: stretch;
  justify-content: flex-start;
  gap: 0;
  position: fixed;
  top: 40px;
  right: 15px;
  // Only as wide/tall as visible toasts — not a full-window overlay.
  width: fit-content;
  max-width: min(var(--toast-width), calc(100vw - 30px));
  height: auto;
  max-height: calc(100vh - 50px);
  overflow: visible;
  z-index: 10005;
  pointer-events: none;
  overscroll-behavior-x: none;
  padding: 10px;
  box-sizing: border-box;
}

.notifications-pool__stack {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  position: relative;
  // Keep width while a toast is `position: absolute` on leave.
  width: var(--toast-width);
  min-width: min(var(--toast-width), 100%);
  max-width: 100%;

  &:empty {
    display: none;
  }
}

.notifications-pool__item {
  min-width: 0;
}

// Only the icons and the expanded card catch the pointer.
.notifications-pool--micro {
  flex-flow: row wrap;
  align-items: flex-end;
  justify-content: flex-end;
  gap: 8px;
  width: var(--toast-width);
  padding: 0;

  .notifications-pool__stack {
    display: contents;
  }

  .notifications-pool__item--expanded {
    order: -1;
    width: 100%;
  }

  .notifications-pool__item :deep(:is(.notification, .task-summary)) {
    width: 100%;
    margin-bottom: 0;
  }
}

// Left of the quick action button. The doubled class wins over the phone positions below.
.notifications-pool.notifications-pool--bottom {
  top: auto;
  right: calc(var(--app-inspector-width, 0px) + 88px);
  max-width: calc(100vw - var(--app-inspector-width, 0px) - 98px);
}

.notifications-pool__more {
  pointer-events: all;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.22);
  border-radius: 10px;
  font-size: 12px;
  letter-spacing: 0;
}

.notifications-pool__actions {
  @include card.surface;
  display: flex;
  gap: 6px;
  width: var(--toast-width);
  max-width: 100%;
  margin-top: 4px;
  padding: 6px;
  pointer-events: all;
}

.notifications-pool__action-btn {
  flex: 0 0 auto;
  letter-spacing: 0;
  text-transform: none;

  &--primary {
    flex: 1 1 auto;
    min-width: 0;
  }
}

.task-summary {
  display: flex;
  align-items: flex-start;
  width: var(--toast-width);
  max-width: 100%;
  margin: 0 0 16px;
  @include card.surface;
  position: relative;
  overflow: hidden;
  pointer-events: all;
  touch-action: pan-y;
  overscroll-behavior-x: none;
  transition: box-shadow 0.3s ease;
  cursor: grab;

  &.swipe-dismiss--swiping {
    transition: none;
    cursor: grabbing;
  }

  &.swipe-dismiss--active {
    user-select: none;
    transition: transform 0.2s ease, opacity 0.2s ease;
  }

  &__body {
    padding-right: 25px;
    flex: 1;
  }

  &__icon {
    @include card.icon;
    margin-inline-end: 10px;
    pointer-events: none;
  }

  &__title {
    @include card.title;
  }

  &__text {
    @include card.text;
  }

  &__actions {
    @include card.actions;
  }

  &__action {
    min-width: 0;
  }

  &__hide-btn {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 24px;
    height: 24px;
    border-radius: 7px;
    font-size: 12px;
  }
}

// Unique name — avoid Vuetify's global slide-x (slides LEFT via translateX(-15px)).
.toast-slide-enter-active,
.toast-slide-leave-active {
  transition: transform 0.28s cubic-bezier(0.4, 0, 0.2, 1), opacity 0.28s ease;
}

.toast-slide-leave-active {
  position: absolute;
  left: 0;
  right: auto;
  width: var(--toast-width);
  max-width: var(--toast-width);
  z-index: 1;
  pointer-events: none;
  will-change: transform, opacity;
}

.toast-slide-enter-from,
.toast-slide-leave-to {
  opacity: 0;
  transform: translateX(120%);
}

.toast-slide-move {
  transition: transform 0.28s ease;
}

@media (max-width: 768px) {
  .notifications-pool {
    top: 34px;
    right: 10px;
    max-height: calc(100vh - 44px);
  }
}

@media (max-width: 480px) {
  .notifications-pool {
    --toast-width: 300px;
    top: 30px;
    right: 5px;
    max-width: calc(100vw - 10px);
  }
}

@media (max-width: 768px) {
  // Keep the header with its close button reachable: in the review mode, and in a dialog on a phone.
  .notifications-pool--review,
  .notifications-pool--quiet.notifications-pool--micro {
    top: 74px;
    max-height: calc(100vh - 84px);
  }
}
</style>
