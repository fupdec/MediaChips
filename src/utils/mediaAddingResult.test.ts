import {expect, it} from 'vitest'
import {mediaAddingResultSummary, mediaAddingResultTab} from './mediaAddingResult'

const counts = (values = {}) => ({added: 0, existing: 0, skipped: 0, errors: 0, ...values})

it.each([
  [{added: 5, existing: 2, errors: 3}, 'added'],
  [{existing: 14, errors: 3}, 'errors'],
  [{existing: 14, skipped: 2}, 'existing'],
  [{skipped: 2}, 'skipped'],
  [{}, 'added'],
])('opens the tab that explains %o', (values, tab) => {
  expect(mediaAddingResultTab(counts(values))).toBe(tab)
})

it('sums up only what happened', () => {
  expect(mediaAddingResultSummary(counts({errors: 3, added: 120}))).toEqual([
    {tab: 'added', count: 120}, {tab: 'errors', count: 3},
  ])
  expect(mediaAddingResultSummary(counts())).toEqual([])
})
