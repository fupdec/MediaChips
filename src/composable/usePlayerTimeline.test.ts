import {createApp} from 'vue'
import {createPinia, setActivePinia} from 'pinia'
import {describe, it, expect, vi} from 'vitest'
import {usePlayerStore} from '@/stores/player'
import {findMarkToJump, getMarkStatusLabel, getTimelineTimeAt, isTimelineGapSeekTarget, usePlayerTimeline} from '@/composable/usePlayerTimeline'
import type { PlayerMark } from '@/types/player'

describe('usePlayerTimeline helpers', () => {
  const marks: PlayerMark[] = [
    {id: 1, time: 10, name: 'A', type: 'favorite'},
    {id: 2, time: 30, name: 'B', type: 'favorite'},
    {id: 3, time: 50, name: 'C', type: 'favorite'},
  ]

  it('finds previous mark before current time', () => {
    expect(findMarkToJump(marks, 35, 'prev')).toEqual(marks[0])
    expect(findMarkToJump(marks, 41, 'prev')).toEqual(marks[1])
    expect(findMarkToJump(marks, 12, 'prev')).toBeNull()
  })

  it('finds next mark after current time', () => {
    expect(findMarkToJump(marks, 12, 'next')).toEqual(marks[1])
    expect(findMarkToJump(marks, 35, 'next')).toEqual(marks[2])
  })

  it('returns null when no mark matches', () => {
    expect(findMarkToJump(marks, 4, 'prev')).toBeNull()
    expect(findMarkToJump(marks, 60, 'next')).toBeNull()
  })

  it('builds mark status label', () => {
    expect(getMarkStatusLabel({type: 'meta', time: 0, 'tag.name': 'Tag A'})).toBe('Tag A')
    expect(getMarkStatusLabel({type: 'favorite', time: 0, name: 'Intro'})).toBe('Intro')
    expect(getMarkStatusLabel(null)).toBe('')
  })
})

describe('getTimelineTimeAt', () => {
  const rect = {left: 100, width: 400}

  it('maps the pointer position to seconds', () => {
    expect(getTimelineTimeAt(300, rect, 120)).toBe(60)
  })

  it('clamps clicks outside the track to its ends', () => {
    expect(getTimelineTimeAt(50, rect, 120)).toBe(0)
    expect(getTimelineTimeAt(900, rect, 120)).toBe(120)
  })

  it('returns null without a track or duration', () => {
    expect(getTimelineTimeAt(300, {left: 0, width: 0}, 120)).toBeNull()
    expect(getTimelineTimeAt(300, rect, 0)).toBeNull()
    expect(getTimelineTimeAt(300, rect, Number.NaN)).toBeNull()
  })

  it('seeks from the empty timeline area but leaves the slider and marks to their own handlers', () => {
    const timeline = document.createElement('div')
    timeline.className = 'timeline'
    timeline.innerHTML = '<div class="v-slider"><div class="v-slider__container"><i class="track"></i></div></div>'
      + '<div class="timeline-hover"><div class="timeline-hover__dot"></div></div><div class="mark"><span></span></div>'
    expect(isTimelineGapSeekTarget(timeline)).toBe(true)
    expect(isTimelineGapSeekTarget(timeline.querySelector('.v-slider'))).toBe(true)
    expect(isTimelineGapSeekTarget(timeline.querySelector('.timeline-hover__dot'))).toBe(true)
    expect(isTimelineGapSeekTarget(timeline.querySelector('.track'))).toBe(false)
    expect(isTimelineGapSeekTarget(timeline.querySelector('.mark span'))).toBe(false)
    expect(isTimelineGapSeekTarget(null)).toBe(false)
  })
})

describe('timeline hover', () => {
  it('stays hidden when the pointer leaves in the same frame as its last move', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    const player = usePlayerStore()
    player.duration = 100
    let timeline!: ReturnType<typeof usePlayerTimeline>
    const app = createApp({setup() { timeline = usePlayerTimeline({emit: vi.fn() as never}); return () => null }})
    app.use(pinia)
    app.mount(document.createElement('div'))
    const block = document.createElement('div')
    block.getBoundingClientRect = () => ({left: 0, right: 200, width: 200, top: 0, bottom: 20, height: 20}) as DOMRect
    const move = () => {
      const event = {currentTarget: block, target: block, clientX: 100} as unknown as MouseEvent
      timeline.saveEvent(event)
      timeline.showPreview(event)
    }
    const frame = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))

    move()
    await frame()
    expect(player.progress_hover).not.toBeNull()
    move()
    timeline.clearPreviewHover()
    await frame()
    expect(player.progress_hover).toBeNull()
    app.unmount()
  })
})
