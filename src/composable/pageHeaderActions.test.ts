import {afterEach, describe, expect, it} from 'vitest'
import {effectScope, nextTick, ref} from 'vue'
import {pageHeaderActions, resetPageHeaderActions, usePageHeaderActions} from './pageHeaderActions'

afterEach(() => resetPageHeaderActions())

describe('usePageHeaderActions', () => {
  it('shows the page actions while the page lives and follows their state', async () => {
    const count = ref(1)
    const page = effectScope()
    page.run(() => usePageHeaderActions(() => [
      {id: 'clips', icon: 'movie', text: `Clips (${count.value})`, run: () => {}},
    ]))
    expect(pageHeaderActions.value.map(action => action.text)).toEqual(['Clips (1)'])

    count.value = 3
    await nextTick()
    expect(pageHeaderActions.value.map(action => action.text)).toEqual(['Clips (3)'])

    page.stop()
    expect(pageHeaderActions.value).toEqual([])
  })

  it('drops the actions while the page returns none', async () => {
    const enabled = ref(true)
    const page = effectScope()
    page.run(() => usePageHeaderActions(() => (enabled.value ? [{id: 'a', icon: 'x', text: 'A', run: () => {}}] : [])))
    enabled.value = false
    await nextTick()
    expect(pageHeaderActions.value).toEqual([])
    page.stop()
  })
})
