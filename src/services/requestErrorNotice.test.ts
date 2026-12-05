import {AxiosError, AxiosHeaders} from 'axios'
import {createPinia, setActivePinia} from 'pinia'
import {beforeEach, describe, expect, it} from 'vitest'
import {useNotificationsStore} from '@/stores/notifications'
import {notifyRequestError} from './requestErrorNotice'

describe('notifyRequestError', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('shows the server message as an error notification', async () => {
    const error = new AxiosError('Request failed', 'ERR_BAD_REQUEST', undefined, undefined, {
      status: 409,
      statusText: 'Conflict',
      headers: {},
      config: {headers: new AxiosHeaders()},
      data: {message: 'A tab with this name already exists'},
    })
    await notifyRequestError(error)
    const [notice] = useNotificationsStore().notifications
    expect(notice).toMatchObject({type: 'error', text: 'A tab with this name already exists'})
  })

  it('falls back to a generic text when the error has no message', async () => {
    await notifyRequestError({})
    const [notice] = useNotificationsStore().notifications
    expect(notice?.type).toBe('error')
    expect(String(notice?.text || '').length).toBeGreaterThan(0)
  })
})
