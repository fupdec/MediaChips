import {describe, it, expect} from 'vitest'
import {findMarkToJump, getMarkStatusLabel, getTimelineTimeAt, isTimelineGapSeekTarget} from '@/composable/usePlayerTimeline'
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
