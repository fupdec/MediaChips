import {describe, expect, it} from 'vitest'
import {createPinia, setActivePinia} from 'pinia'
import {nextNotificationId, useNotificationsStore} from './notifications'

describe('notifications store', () => {
  it('generates unique ids for same-ms bursts', () => {
    const ids = new Set(Array.from({length: 20}, () => nextNotificationId()))
    expect(ids.size).toBe(20)
  })

  it('setNotification returns id and keeps toast visible in pool', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()

    const id = store.setNotification({
      type: 'info',
      title: 'Test',
      text: 'Hello',
      timeout: 30,
    })

    expect(store.getNotifications.some(n => n.id === id)).toBe(true)
    // Auto-dismiss is owned by Notification.vue (rAF + hover pause), not the store.
    expect(store.notifications.some(n => n.id === id && !n.hidden)).toBe(true)
  })

  it('captures readable object context alongside existing details', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()
    const context = ['Actor', 'Avatar']
    const id = store.setNotification({title: 'Image deleted', text: 'photo.jpg', context})
    context[0] = 'Changed later'
    expect(store.notifications.find(n => n.id === id)?.text).toBe('photo.jpg\nActor · Avatar')
  })

  it('adds a related database file path to notification text', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()

    const id = store.setNotification({
      type: 'error',
      title: 'Operation failed',
      text: 'Could not process the file',
      filePath: '/videos/example.mp4',
    })

    const notification = store.notifications.find(n => n.id === id)
    expect(notification?.title).toBe('Operation failed')
    expect(notification?.text).toBe('Could not process the file\n/videos/example.mp4')
  })

  it('hideNotification archives toast without removing it', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()

    const id = store.setNotification({
      type: 'info',
      title: 'Test',
      text: 'Hello',
      timeout: 30,
    })
    store.hideNotification(id)

    expect(store.getNotifications.some(n => n.id === id)).toBe(false)
    expect(store.notifications.some(n => n.id === id && n.hidden)).toBe(true)
  })

  it('hideAllNotifications hides the entire pool and preserves notification history', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()
    const ids = Array.from({length: 5}, (_, index) =>
      store.setNotification({type: 'info', text: String(index), timeout: 0}),
    )

    store.hideAllNotifications()

    expect(store.getNotifications).toEqual([])
    expect(store.getNotificationsHidden.map(notification => notification.id)).toEqual(ids)
    expect(store.show).toBe(false)
    store.setNotification({type: 'info', text: 'New notification', timeout: 0})
    expect(store.getNotifications).toHaveLength(1)
  })

  it('closeAllNotifications clears pool and menu', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()

    store.setNotification({type: 'info', title: 'A', text: '1', timeout: 0})
    store.setNotification({type: 'success', title: 'B', text: '2', timeout: 0})
    store.closeAllNotifications()

    expect(store.notifications).toHaveLength(0)
    expect(store.show).toBe(false)
  })

  it('opening the notifications panel leaves live toasts visible in the pool', () => {
    setActivePinia(createPinia())
    const store = useNotificationsStore()

    const id = store.setNotification({
      type: 'info',
      title: 'Live',
      text: 'Still toasting',
      timeout: 0,
    })
    store.show = true

    expect(store.getNotifications.some(n => n.id === id)).toBe(true)
    expect(store.notifications.some(n => n.id === id && !n.hidden)).toBe(true)
  })
})

it('keeps one report per duplicate scan even after archiving it', () => {
  setActivePinia(createPinia())
  const store = useNotificationsStore()
  const report = {dedupeKey: 'scan-1', title: 'Duplicates'}
  const id = store.setNotification(report)
  expect(store.setNotification(report)).toBe(id)
  expect(store.getNotifications).toHaveLength(1)
  store.hideNotification(id)
  expect(store.setNotification(report)).toBe(id)
  expect(store.getNotificationsHidden).toHaveLength(1)
  expect(store.setNotification({...report, dedupeKey: 'scan-2'})).not.toBe(id)
})
