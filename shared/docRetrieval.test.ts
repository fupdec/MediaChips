import {expect, it} from 'vitest'
import {stripDocHtml} from './docRetrieval'

it('turns handbook HTML into plain text', () => {
  expect(stripDocHtml('<p>Hello&nbsp;<b>world</b></p>')).toBe('Hello world')
})
