import {afterEach, expect, it, vi} from 'vitest'
import {createMemoryHistory, createRouter} from 'vue-router'
import {confirmLeave, installLeaveCheck, registerLeaveCheck} from './leaveCheck'

let unregister = () => {}
afterEach(() => unregister())

async function setup(answer: boolean) {
  const page = {render: () => null}
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{path: '/media', component: page}, {path: '/settings', component: page}],
  })
  installLeaveCheck(router)
  const later = vi.fn()
  await router.push('/media?mediaTypeId=1')
  router.beforeEach(() => { later() })
  const check = vi.fn(async () => answer)
  unregister = registerLeaveCheck(check)
  return {router, check, later}
}

it('cancels leaving before later guards can reset the list', async () => {
  const {router, check, later} = await setup(false)
  await router.push('/settings')
  await router.push('/media?mediaTypeId=2')
  expect(check).toHaveBeenCalledTimes(2)
  expect(later).not.toHaveBeenCalled()
  expect(router.currentRoute.value.fullPath).toBe('/media?mediaTypeId=1')
})

it('leaves after a positive answer and ignores presentation changes', async () => {
  const {router, check} = await setup(true)
  await router.push('/media?mediaTypeId=1&page=2')
  expect(check).not.toHaveBeenCalled()
  await router.push('/settings')
  expect(check).toHaveBeenCalledOnce()
  expect(router.currentRoute.value.path).toBe('/settings')
})

it('allows leaving when no inspector is registered', async () => {
  expect(await confirmLeave()).toBe(true)
})
