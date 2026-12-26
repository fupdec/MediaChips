import {beforeEach, expect, it} from 'vitest'
import {nextTick} from 'vue'
import {useCollapsedSection} from './useCollapsedSection'

beforeEach(() => localStorage.clear())

it('starts expanded and remembers the state for the next page', async () => {
  const first = useCollapsedSection('tag-page')
  expect(first.value).toBe(false)

  first.value = true
  await nextTick()
  expect(useCollapsedSection('tag-page').value).toBe(true)
  expect(useCollapsedSection('other').value).toBe(false)

  first.value = false
  await nextTick()
  expect(useCollapsedSection('tag-page').value).toBe(false)
})
