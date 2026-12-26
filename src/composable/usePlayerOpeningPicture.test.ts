import {createPinia, setActivePinia} from 'pinia'
import {effectScope, nextTick, ref, type EffectScope} from 'vue'
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import type {PlayerPlaylistItem} from '@/types/stores'
import {usePlayerOpeningPicture} from './usePlayerOpeningPicture'

vi.mock('vue', async importOriginal => ({
  ...await importOriginal<typeof import('vue')>(), onBeforeUnmount: vi.fn(),
}))

describe('usePlayerOpeningPicture', () => {
  let player: ReturnType<typeof usePlayerStore>
  let video: HTMLVideoElement
  let readyState: number
  let drawImage: ReturnType<typeof vi.fn>
  let picture: ReturnType<typeof usePlayerOpeningPicture>
  let scope: EffectScope

  const replaceSrc = (src: string) => {
    video.setAttribute('src', src)
    readyState = 0
  }
  const showFrame = () => {
    readyState = 4
    video.dispatchEvent(new Event('loadeddata'))
  }
  const open = (index: number) => {
    player.nowPlaying = index
    player.mediaOpening = true
    replaceSrc(`/video/${index}`)
  }

  beforeEach(() => {
    vi.useFakeTimers()
    setActivePinia(createPinia())
    player = usePlayerStore()
    video = document.createElement('video')
    readyState = 0
    Object.defineProperty(video, 'readyState', {get: () => readyState})
    Object.defineProperty(video, 'videoWidth', {value: 3840})
    Object.defineProperty(video, 'videoHeight', {value: 2160})
    drawImage = vi.fn()
    const canvas = document.createElement('canvas')
    vi.spyOn(canvas, 'getContext').mockReturnValue({drawImage} as never)
    player.active = true
    player.player = video
    player.playlist = [
      {id: 1, path: '/a.mp4', key: 'a'}, {id: 2, path: '/b.mp4', key: 'b'}, {id: 1, path: '/a.mp4', key: 'a-clip'},
    ] as PlayerPlaylistItem[]
    scope = effectScope()
    picture = scope.run(() => usePlayerOpeningPicture(player, ref(canvas)))!
    open(0)
  })
  afterEach(() => {
    scope.stop()
    vi.useRealTimers()
  })

  it('shows the thumb on the first open until the video has a frame', () => {
    expect(picture.posterVisible.value).toBe(true)
    showFrame()
    expect(picture.posterVisible.value).toBe(false)
    expect(player.mediaOpening).toBe(false)
  })

  it('holds the last frame, not the thumb, when transcoding replaces the source', () => {
    showFrame()
    player.sourceReplaceCount += 1
    replaceSrc('/video/0/transcode')
    expect(drawImage).toHaveBeenCalledOnce()
    expect(picture.heldFrameVisible.value).toBe(true)
    expect(picture.posterVisible.value).toBe(false)
    // Seeking again before the first stream has a frame keeps the same picture.
    player.sourceReplaceCount += 1
    replaceSrc('/video/0/transcode?start=9')
    expect(picture.heldFrameVisible.value).toBe(true)
    showFrame()
    expect(picture.heldFrameVisible.value).toBe(false)
  })

  it('holds the frame when the same video is opened again', () => {
    showFrame()
    open(2)
    expect(picture.heldFrameVisible.value).toBe(true)
    expect(picture.posterVisible.value).toBe(false)
  })

  it('never shows the frame of another video', () => {
    showFrame()
    open(1)
    expect(picture.posterVisible.value).toBe(true)
    expect(drawImage).not.toHaveBeenCalled()
  })

  it('switches from a held frame to the thumb when another video is picked meanwhile', () => {
    showFrame()
    open(2)
    player.nowPlaying = 1
    expect(picture.heldFrameVisible.value).toBe(false)
    expect(picture.posterVisible.value).toBe(true)
  })

  it('keeps the thumb while a file that never played falls back to transcoding', () => {
    video.dispatchEvent(new Event('error'))
    player.sourceReplaceCount += 1
    replaceSrc('/video/0/transcode')
    expect(picture.posterVisible.value).toBe(true)
    showFrame()
    expect(picture.posterVisible.value).toBe(false)
  })

  it('leaves the picture to mpv within one video', () => {
    player.nativeEngine = true
    showFrame()
    vi.advanceTimersByTime(200)
    player.mediaOpening = true
    expect(picture.heldFrameVisible.value).toBe(false)
    expect(picture.posterVisible.value).toBe(false)
  })

  it('uncovers on a final error and forgets the frame when the player closes', async () => {
    player.playbackError = true
    await nextTick()
    expect(picture.posterVisible.value).toBe(false)
    player.playbackError = false
    await nextTick()
    showFrame()
    player.active = false
    await nextTick()
    player.active = true
    open(0)
    expect(picture.posterVisible.value).toBe(true)
  })
})
