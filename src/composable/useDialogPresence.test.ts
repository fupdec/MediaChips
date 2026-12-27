import {afterEach, describe, expect, it} from 'vitest'
import {effectScope, nextTick, type Ref} from 'vue'
import {useDialogPresence} from './useDialogPresence'

let scope = effectScope()

function start(): Ref<boolean> {
  scope = effectScope()
  return scope.run(() => useDialogPresence())!
}

function addOverlay(classes: string) {
  let container = document.querySelector('.v-overlay-container')
  if (!container) {
    container = document.createElement('div')
    container.className = 'v-overlay-container'
    document.body.append(container)
  }
  const overlay = document.createElement('div')
  overlay.className = `v-overlay ${classes}`
  container.append(overlay)
  return overlay
}

afterEach(() => {
  scope.stop()
  document.body.innerHTML = ''
})

describe('useDialogPresence', () => {
  it('sees a dialog that was already open', () => {
    addOverlay('v-dialog v-overlay--active')
    expect(start().value).toBe(true)
  })

  it('follows dialogs opened and closed later, with the container created on demand', async () => {
    const open = start()
    expect(open.value).toBe(false)

    const first = addOverlay('v-dialog v-overlay--active')
    await nextTick()
    expect(open.value).toBe(true)

    const second = addOverlay('v-dialog')
    await nextTick()
    second.classList.add('v-overlay--active')
    first.remove()
    await nextTick()
    expect(open.value).toBe(true)

    second.classList.remove('v-overlay--active')
    await nextTick()
    expect(open.value).toBe(false)
  })

  it('ignores menus and tooltips', async () => {
    const open = start()
    addOverlay('v-menu v-overlay--active')
    await nextTick()
    expect(open.value).toBe(false)
  })
})
