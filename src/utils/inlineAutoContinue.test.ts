import {describe, expect, it} from 'vitest'
import {
  findFieldTextInput,
  findInlineContinuation,
  isCaretAtValueEnd,
  isInlineContinueAcceptKey,
  planSelectedContinuation,
} from './inlineAutoContinue'

describe('findInlineContinuation', () => {
  it('keeps list order by default and can prefer the shortest match', () => {
    expect(findInlineContinuation('por', ['Portrait', 'port'])).toEqual({
      completion: 'Portrait',
      suffix: 'trait',
    })
    expect(findInlineContinuation('por', ['Portrait', 'port'], {prefer: 'shortest'})).toEqual({
      completion: 'port',
      suffix: 't',
    })
  })

  it('skips exact matches and empty / short queries', () => {
    expect(findInlineContinuation('Portrait', ['Portrait', 'Portraiture'])).toEqual({
      completion: 'Portraiture',
      suffix: 'ure',
    })
    expect(findInlineContinuation('', ['Portrait'])).toBeNull()
    expect(findInlineContinuation('  por', ['Portrait'])).toBeNull()
  })

  it('honours minPrefix and ignores blank candidates', () => {
    expect(findInlineContinuation('p', ['Portrait'], {minPrefix: 2})).toBeNull()
    expect(findInlineContinuation('po', ['', '  ', 'Portrait'], {minPrefix: 2})).toEqual({
      completion: 'Portrait',
      suffix: 'rtrait',
    })
  })

  it('is case-insensitive for matching', () => {
    expect(findInlineContinuation('NEO', ['neon lights'])).toEqual({
      completion: 'neon lights',
      suffix: 'n lights',
    })
  })
})

describe('isCaretAtValueEnd / isInlineContinueAcceptKey', () => {
  it('requires a collapsed caret at the end', () => {
    expect(isCaretAtValueEnd({value: 'ab', selectionStart: 2, selectionEnd: 2})).toBe(true)
    expect(isCaretAtValueEnd({value: 'ab', selectionStart: 1, selectionEnd: 1})).toBe(false)
    expect(isCaretAtValueEnd({value: 'ab', selectionStart: 0, selectionEnd: 2})).toBe(false)
    expect(isCaretAtValueEnd(null)).toBe(false)
  })

  it('accepts Tab, ArrowRight and End', () => {
    expect(isInlineContinueAcceptKey('Tab')).toBe(true)
    expect(isInlineContinueAcceptKey('ArrowRight')).toBe(true)
    expect(isInlineContinueAcceptKey('End')).toBe(true)
    expect(isInlineContinueAcceptKey('Enter')).toBe(false)
  })
})

describe('planSelectedContinuation', () => {
  it('selects the untyped suffix and skips deletions', () => {
    expect(planSelectedContinuation('por', ['Portrait'])).toEqual({
      value: 'Portrait',
      selectFrom: 3,
    })
    expect(planSelectedContinuation('po', ['Portrait'], {wasDeleting: true})).toBeNull()
  })
})

describe('findFieldTextInput', () => {
  it('returns the element itself or the first nested text input', () => {
    const input = document.createElement('input')
    expect(findFieldTextInput(input)).toBe(input)

    const wrap = document.createElement('div')
    const nested = document.createElement('input')
    wrap.appendChild(nested)
    expect(findFieldTextInput(wrap)).toBe(nested)
    expect(findFieldTextInput(null)).toBeNull()
  })
})
