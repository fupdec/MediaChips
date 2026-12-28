import {expect, it} from 'vitest'
import {FLOW_MAX_RISE, flowKeyframes, pairFlowItems, type FlowRect} from './deckControlsFlow'

const rect = (left: number, top = 0, width = 40, height = 40): FlowRect => ({left, top, width, height})
const item = (el: string, left = 0) => ({el, rect: rect(left)})

it('matches the same buttons and the wide field with its icon, not the deck-only slider', () => {
  const pairs = pairFlowItems(
    [item('slider', 1), item('field', 2), item('group', 3), item('filter', 4)],
    [item('icon'), item('group'), item('filter')],
  )
  expect(pairs.map(pair => [pair.item.el, pair.from?.left])).toEqual([
    ['icon', 2],
    ['group', 3],
    ['filter', 4],
  ])
})

it('leaves a control without a counterpart unmatched', () => {
  const pairs = pairFlowItems([item('filter', 4)], [item('new'), item('filter')])
  expect(pairs.map(pair => pair.from?.left ?? null)).toEqual([null, 4])
})

it('starts at the old height without any sideways move', () => {
  const frames = flowKeyframes(rect(100, 60), rect(200, 10, 20, 20))
  expect(frames[0]).toEqual({opacity: 0, transform: 'translateY(60px) scale(2)'})
  expect(frames.at(-1)?.transform).toBe('none')
})

it('limits the way after a jump and never comes from above the bar', () => {
  const start = (top: number) => flowKeyframes(rect(0, top), rect(0, 10))[0].transform
  expect(start(-5000)).toBe('translateY(0px) scale(1)')
  expect(start(5000)).toBe(`translateY(${FLOW_MAX_RISE}px) scale(1)`)
})
