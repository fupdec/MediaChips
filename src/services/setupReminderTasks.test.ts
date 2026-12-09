import {beforeEach, describe, expect, it, vi} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {useTasksStore} from '@/stores/tasks'
import {
  ADULT_SETUP_REMINDER_KIND,
  LIBRARY_PROFILE_REMINDER_KIND,
  clearSetupReminderTask,
  upsertSetupReminderTask,
} from './setupReminderTasks'

describe('setupReminderTasks', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('creates a sticky done task with open click', () => {
    const onOpen = vi.fn()
    const id = upsertSetupReminderTask(LIBRARY_PROFILE_REMINDER_KIND, {
      title: 'Profile',
      subtitle: 'Later',
      icon: 'shape-outline',
      onOpen,
    })

    const task = useTasksStore().list.find((item) => item.id === id)
    expect(task).toMatchObject({
      title: 'Profile',
      subtitle: 'Later',
      done: true,
      reminderKind: LIBRARY_PROFILE_REMINDER_KIND,
    })
    expect(typeof task?.click).toBe('function')
    ;(task?.click as () => void)()
    expect(onOpen).toHaveBeenCalledOnce()
  })

  it('updates the same reminder instead of duplicating', () => {
    const first = upsertSetupReminderTask(ADULT_SETUP_REMINDER_KIND, {
      title: 'A',
      subtitle: '1',
      icon: 'shield-search',
      onOpen: () => undefined,
    })
    const second = upsertSetupReminderTask(ADULT_SETUP_REMINDER_KIND, {
      title: 'B',
      subtitle: '2',
      icon: 'shield-search',
      onOpen: () => undefined,
    })

    expect(second).toBe(first)
    expect(useTasksStore().list.filter((task) => (
      task.reminderKind === ADULT_SETUP_REMINDER_KIND
    ))).toHaveLength(1)
    expect(useTasksStore().list.find((task) => task.id === first)?.title).toBe('B')
  })

  it('clears a reminder kind', () => {
    upsertSetupReminderTask(LIBRARY_PROFILE_REMINDER_KIND, {
      title: 'Profile',
      subtitle: 'Later',
      icon: 'shape-outline',
      onOpen: () => undefined,
    })
    clearSetupReminderTask(LIBRARY_PROFILE_REMINDER_KIND)
    expect(useTasksStore().list.some((task) => (
      task.reminderKind === LIBRARY_PROFILE_REMINDER_KIND
    ))).toBe(false)
  })
})
