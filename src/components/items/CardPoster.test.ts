import {afterEach, describe, expect, it, vi} from 'vitest'
import {createApp, h, nextTick, reactive} from 'vue'
import CardPoster from './CardPoster.vue'

let cleanup = () => {}
afterEach(() => cleanup())

describe('CardPoster', () => {
  it('starts the native poster eagerly and forwards load and failure for thumbnail recovery', async () => {
    const onLoad = vi.fn()
    const onError = vi.fn()
    const props = reactive({src: '/poster.jpg', cover: false, aspectRatio: 16 / 9})
    const host = document.createElement('div')
    const app = createApp({render: () => h(CardPoster, {...props, onLoad, onError})})
    app.mount(host)
    cleanup = () => app.unmount()

    const image = host.querySelector('img')!
    expect(image.getAttribute('src')).toBe('/poster.jpg')
    expect(image.getAttribute('loading')).toBe('eager')
    expect(image.getAttribute('decoding')).toBe('async')
    expect(host.firstElementChild!.classList.contains('card-poster--cover')).toBe(false)
    expect(host.querySelectorAll('*')).toHaveLength(2)
    image.dispatchEvent(new Event('load'))
    expect(onLoad).toHaveBeenCalledOnce()

    props.src = '/retry.jpg'
    props.cover = true
    await nextTick()
    expect(host.querySelector('img')).toBe(image)
    expect(image.getAttribute('src')).toBe('/retry.jpg')
    expect(host.firstElementChild!.classList.contains('card-poster--cover')).toBe(true)
    image.dispatchEvent(new Event('error'))
    expect(onError).toHaveBeenCalledOnce()
  })
})
