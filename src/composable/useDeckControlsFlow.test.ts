import {afterEach, beforeEach, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, ref, Teleport} from 'vue'
import {useDeckControlsFlow} from './useDeckControlsFlow'

let reduced = false
let finish: Array<() => void> = []
const cancel = vi.fn()
const animate = vi.fn((_frames: Keyframe[], _options: KeyframeAnimationOptions) => ({
  cancel,
  finished: new Promise<void>((resolve) => { finish.push(resolve) }),
}))
let cleanup: (() => void) | undefined

beforeEach(() => {
  reduced = false
  finish = []
  Object.defineProperty(Element.prototype, 'animate', {configurable: true, value: animate})
  vi.stubGlobal('matchMedia', () => ({matches: reduced}))
})
afterEach(() => {
  cleanup?.()
  Reflect.deleteProperty(Element.prototype, 'animate')
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  vi.clearAllMocks()
})

function mount() {
  const inAppBar = ref(false)
  const controls = ref<HTMLElement | null>(null)
  const placeholder = ref<HTMLElement | null>(null)
  const root = document.createElement('div')
  const bar = document.createElement('div')
  const app = createApp({
    setup() {
      useDeckControlsFlow(inAppBar, controls, placeholder)
      return () => [
        inAppBar.value ? h('div', {ref: placeholder, class: 'placeholder'}) : null,
        h(Teleport, {to: bar, disabled: !inAppBar.value}, [
          h('div', {ref: controls, class: 'controls'}, [h('input', {id: 'sort'}), h('button')]),
        ]),
      ]
    },
  })
  app.mount(root)
  cleanup = () => { app.unmount(); cleanup = undefined }
  return {inAppBar, controls, root}
}

const inPlace = {opacity: 1, transform: 'translateY(0px)'}
const above = {opacity: 0, transform: 'translateY(-8px)'}
const below = {opacity: 0, transform: 'translateY(8px)'}

it('fades a copy out in the deck while the buttons fade in together in the app bar', async () => {
  const {inAppBar, controls, root} = mount()
  expect(animate).not.toHaveBeenCalled()
  controls.value!.querySelector('input')!.value = 'Name'
  inAppBar.value = true
  await nextTick()

  const copy = root.querySelector('.placeholder input') as HTMLInputElement
  expect(copy.value).toBe('Name')
  expect(copy.id).toBe('')
  expect(animate.mock.calls.map(([frames]) => frames)).toEqual([[below, inPlace], [inPlace, above]])

  for (const done of finish) done()
  await vi.waitFor(() => expect(root.querySelector('.placeholder')?.children).toHaveLength(0))
})

it('lowers the buttons straight down when they return, dropping an unfinished move', async () => {
  const {inAppBar, root} = mount()
  inAppBar.value = true
  await nextTick()
  inAppBar.value = false
  await nextTick()
  expect(cancel).toHaveBeenCalledTimes(2)
  expect(animate).toHaveBeenCalledTimes(3)
  expect(animate.mock.calls[2][0]).toEqual([above, inPlace])
  expect(root.querySelectorAll('.controls')).toHaveLength(1)
})

it('does not animate or leave a copy with reduced motion', async () => {
  reduced = true
  const {inAppBar, root} = mount()
  inAppBar.value = true
  await nextTick()
  expect(animate).not.toHaveBeenCalled()
  expect(root.querySelector('.controls')).toBeNull()
})
