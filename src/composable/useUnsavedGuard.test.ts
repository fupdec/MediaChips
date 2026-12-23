import {expect, it, vi} from 'vitest'
import {ref} from 'vue'
import {useUnsavedGuard} from './useUnsavedGuard'

function setup() {
  const form = ref({name: ''})
  const busy = ref(false)
  const close = vi.fn()
  return {form, busy, close, guard: useUnsavedGuard({snapshot: () => form.value, close, busy: () => busy.value})}
}

it('closes an untouched form at once', () => {
  const {guard, close} = setup()
  guard.onToggle(false)
  expect(close).toHaveBeenCalledOnce()
  expect(guard.confirmOpen.value).toBe(false)
})

it('asks before dropping changes and closes only after discard', () => {
  const {guard, close, form} = setup()
  form.value.name = 'New'
  expect(guard.dirty.value).toBe(true)
  guard.requestClose()
  expect(close).not.toHaveBeenCalled()
  expect(guard.confirmOpen.value).toBe(true)
  guard.discard()
  expect(close).toHaveBeenCalledOnce()
  expect(guard.confirmOpen.value).toBe(false)
})

it('treats loaded, saved and reverted values as clean', () => {
  const {guard, close, form} = setup()
  form.value = {name: 'Loaded'}
  guard.markClean()
  form.value.name = 'Edited'
  form.value.name = 'Loaded'
  guard.requestClose()
  expect(close).toHaveBeenCalledOnce()
})

it('ignores close requests while busy', () => {
  const {guard, close, busy} = setup()
  busy.value = true
  guard.requestClose()
  expect(close).not.toHaveBeenCalled()
})
