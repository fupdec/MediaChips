import {useTasksStore} from '@/stores/tasks'
import type {TaskItem} from '@/types/stores'

export const LIBRARY_PROFILE_REMINDER_KIND = 'reminder:library-profile'
export const ADULT_SETUP_REMINDER_KIND = 'reminder:adult-setup'

type ReminderKind =
  | typeof LIBRARY_PROFILE_REMINDER_KIND
  | typeof ADULT_SETUP_REMINDER_KIND

function findReminderTask(kind: ReminderKind): TaskItem | undefined {
  return useTasksStore().list.find((task) => task.reminderKind === kind)
}

/** Keep one sticky reminder task per kind until completed or manually closed. */
export function upsertSetupReminderTask(
  kind: ReminderKind,
  data: {
    title: string
    subtitle: string
    icon: string
    clickLabel?: string
    onOpen: () => void
  },
): string {
  const tasks = useTasksStore()
  const existing = findReminderTask(kind)
  const patch: Partial<TaskItem> = {
    title: data.title,
    subtitle: data.subtitle,
    icon: data.icon,
    color: 'primary',
    // done=true → Close (not Stop); stays in Notifications until the user dismisses it
    // or setup finishes and clearSetupReminderTask runs.
    done: true,
    reminderKind: kind,
    clickLabel: data.clickLabel,
    click: () => {
      data.onOpen()
    },
    action: undefined,
  }

  if (existing) {
    tasks.updateTask(existing.id, patch)
    return existing.id
  }

  return tasks.setTask(patch)
}

export function hasSetupReminderTask(kind: ReminderKind): boolean {
  return Boolean(findReminderTask(kind))
}

export function clearSetupReminderTask(kind: ReminderKind): void {
  const tasks = useTasksStore()
  for (const task of [...tasks.list]) {
    if (task.reminderKind === kind) {
      tasks.removeTask(task.id)
    }
  }
}
