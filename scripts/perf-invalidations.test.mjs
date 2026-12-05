import {describe, expect, it} from 'vitest'
import {describeTraceNode, mergeInvalidationSummaries, summarizeInvalidations} from './perf-invalidations.mjs'

describe('describeTraceNode', () => {
  it('keeps the tag and the first two meaningful classes', () => {
    expect(describeTraceNode("DIV id='row-3' class='v-theme--dark item item--video big'")).toBe('div.item.item--video')
    expect(describeTraceNode('IMG')).toBe('img')
    expect(describeTraceNode(undefined)).toBe('?')
  })
})

describe('summarizeInvalidations', () => {
  const event = (name, data) => ({name, args: {data}})

  it('counts DOM changes, recalc reasons and matched selectors', () => {
    const summary = summarizeInvalidations([
      event('ScheduleStyleInvalidationTracking', {changedClass: 'is-scrolling', nodeName: "MAIN class='main-scroll'"}),
      event('ScheduleStyleInvalidationTracking', {changedClass: 'is-scrolling', nodeName: "MAIN class='main-scroll'"}),
      event('ScheduleStyleInvalidationTracking', {changedAttribute: 'src', nodeName: "IMG class='thumb'"}),
      event('StyleRecalcInvalidationTracking', {reason: 'Node inserted', nodeName: "DIV class='item'"}),
      event('StyleInvalidatorInvalidationTracking', {
        reason: 'Invalidation set matched class',
        nodeName: "DIV class='item'",
        selectors: [{selector: '.main-scroll:has(.session-focus-bar) .deck'}, '.item:hover'],
      }),
      {name: 'UpdateLayoutTree', args: {}},
    ])
    expect(summary.scheduled).toEqual([['class is-scrolling on main.main-scroll', 2], ['attr src on img.thumb', 1]])
    expect(summary.recalcs).toEqual([
      ['Node inserted on div.item', 1],
      ['Invalidation set matched class on div.item', 1],
    ])
    expect(summary.selectors.map(([selector]) => selector)).toEqual(['.main-scroll:has(.session-focus-bar) .deck', '.item:hover'])
  })

  it('averages runs', () => {
    const merged = mergeInvalidationSummaries([
      {scheduled: [['a', 4]], recalcs: [], selectors: []},
      {scheduled: [['a', 1], ['b', 2]], recalcs: [], selectors: []},
    ])
    expect(merged.scheduled).toEqual([['a', 2.5], ['b', 1]])
  })
})
