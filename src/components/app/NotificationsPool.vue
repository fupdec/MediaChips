<template>
  <div
    class="notifications-pool"
    :class="{
      'notifications-pool--review': reviewStore.active,
      'notifications-pool--quiet': dialogOpen || isPlayerUiActive,
    }"
  >
    <transition name="toast-slide" @before-leave="onBeforeLeave">
      <div
        v-if="taskSummaryItem"
        ref="taskSummaryEl"
        :key="taskSummaryItem.key"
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
      </div>
    </transition>

    <transition-group
      name="toast-slide"
      tag="div"
      class="notifications-pool__stack"
      @before-leave="onBeforeLeave"
    >
      <Notification
        v-for="item in visibleNotificationPoolItems"
        :key="item.key"
        :notification="item.notification"
      />
    </transition-group>

    <div
      v-if="hiddenUnderCutCount > 0"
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
import {computed, nextTick, onUnmounted, ref, watch} from 'vue'
import {useNotificationsStore} from '@/stores/notifications'
import {useReviewModeStore} from '@/stores/reviewMode'
import {useTasksStore} from '@/stores/tasks'
import {useI18n} from 'vue-i18n'
import {useDialogPresence} from '@/composable/useDialogPresence'
import {useSwipeToDismiss} from '@/composable/useSwipeToDismiss'
import {isPlayerUiActive} from '@/utils/playerShellState'
import Notification from '@/components/app/Notification.vue'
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
const taskSummaryVisible = ref(false)
const knownTaskIds = ref(new Set<string>())
const taskSummaryTimer = ref<ReturnType<typeof setTimeout> | null>(null)
const taskSummaryEl = ref<HTMLElement | null>(null)

const hideTaskSummary = () => {
  taskSummaryVisible.value = false
  if (taskSummaryTimer.value) clearTimeout(taskSummaryTimer.value)
  taskSummaryTimer.value = null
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
  taskSummaryTimer.value = setTimeout(() => {
    taskSummaryVisible.value = false
    taskSummaryTimer.value = null
  }, 5000)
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
      key: 'task-summary',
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
    key: 'task-summary',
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

/** Max 2 pool slots total (task summary counts as one). */
const visibleNotificationPoolItems = computed((): NotificationPoolItem[] => {
  const maxNotifications = taskSummaryItem.value ? 1 : 2
  return notificationPoolItems.value.slice(0, maxNotifications)
})

const poolItemsCount = computed(() => (
  (taskSummaryItem.value ? 1 : 0) + notificationPoolItems.value.length
))

const hiddenUnderCutCount = computed(() => Math.max(0, poolItemsCount.value - 2))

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
  if (taskSummaryTimer.value) clearTimeout(taskSummaryTimer.value)
})
</script>

<style scoped lang="scss">
@use "../../assets/styles/notification-card" as card;

// Keep timers running so dismissed overlays do not replay stale messages.
.notifications-pool--quiet :deep(:is(.notification:not([data-critical]), .task-summary, .notifications-pool__actions)) {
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

  // Leave the bell, filter controls and bottom navigation reachable.
  .notifications-pool:not(.notifications-pool--review):has(.notification--compact) {
    top: auto;
    bottom: calc(72px + env(safe-area-inset-bottom));
  }
}

@media (max-width: 768px) {
  // Toasts span the width of a phone: keep the review header with its close button reachable.
  .notifications-pool--review {
    top: 74px;
    max-height: calc(100vh - 84px);
  }
}
</style>
