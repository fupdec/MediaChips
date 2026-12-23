import {describe, expect, it} from 'vitest'
import {notificationContext} from './notificationContext'

describe('notificationContext', () => {
  it('keeps a short sample and counts remaining names', () => {
    expect(notificationContext(['One', 'Two', 'Three', 'Four', 'Five'])).toBe('One · Two · Three · +2')
  })

  it('normalizes whitespace, ignores blanks and removes duplicate context', () => {
    expect(notificationContext([null, '', ' One\n Two ', undefined, 'One Two'])).toBe('One Two')
  })

  it('limits long names without losing the remaining examples', () => {
    expect(notificationContext(['a'.repeat(100), 'clip.mp4'])).toBe(`${'a'.repeat(69)}… · clip.mp4`)
  })
})
