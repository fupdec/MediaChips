import {afterEach, expect, it, vi} from 'vitest'
import {heavyTasksApi} from './heavyTasks'

vi.mock('../apiClient', () => ({apiClient: {}, buildApiUrl: (path: string) => `http://server${path}`}))
vi.mock('../authSession', () => ({getAuthToken: () => 'session'}))
vi.mock('../clientInstance', () => ({clientInstanceHeaders: () => ({'x-client': 'tab-a'})}))

afterEach(() => vi.unstubAllGlobals())

it('releases a lease of a closing page as the same client, with a request that outlives it', () => {
  const fetchMock = vi.fn(async () => new Response(null, {status: 204}))
  vi.stubGlobal('fetch', fetchMock)
  heavyTasksApi.releaseOnUnload('a/b')
  expect(fetchMock).toHaveBeenCalledWith('http://server/api/background-tasks/heavy-leases/a%2Fb', {
    method: 'DELETE',
    keepalive: true,
    headers: {'x-client': 'tab-a', Authorization: 'Bearer session'},
  })
})
