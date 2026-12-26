import {AxiosError, AxiosHeaders} from 'axios'
import {describe, expect, it} from 'vitest'
import {failedEntriesReason, folderOperationErrorText} from './folderOperationError'

const t = (key: string) => `t:${key}`

function apiError(data: unknown): AxiosError {
  return new AxiosError('Request failed', 'ERR_BAD_REQUEST', undefined, undefined, {
    status: 403, statusText: '', headers: {}, config: {headers: new AxiosHeaders()}, data,
  })
}

describe('folderOperationErrorText', () => {
  it('translates a known refusal instead of showing the English server text', () => {
    const error = apiError({message: 'Path is outside configured media roots: /x', code: 'outside_roots'})
    expect(folderOperationErrorText(error, t, 'fallback')).toBe('t:folders_browser.error_outside_roots')
  })

  it('keeps the server message of other errors and uses the fallback without one', () => {
    expect(folderOperationErrorText(apiError({message: 'EIO: i/o error', code: 'EIO'}), t, 'fallback')).toBe('EIO: i/o error')
    expect(folderOperationErrorText({}, t, 'fallback')).toBe('fallback')
  })
})

describe('system errors', () => {
  it('explains missing permissions and a full disk', () => {
    expect(failedEntriesReason([{code: 'EACCES'}, {code: 'EROFS'}], t)).toBe('t:folders_browser.error_no_permission')
    expect(failedEntriesReason([{code: 'ENOSPC'}], t)).toBe('t:folders_browser.error_no_space')
  })
})

describe('failedEntriesReason', () => {
  it('names a reason only when every entry failed for it', () => {
    expect(failedEntriesReason([{code: 'name_exists'}, {code: 'name_exists'}], t)).toBe('t:folders_browser.error_name_exists')
    expect(failedEntriesReason([{code: 'name_exists'}, {code: 'outside_roots'}], t)).toBe('')
    expect(failedEntriesReason([{code: 'name_exists'}, {}], t)).toBe('')
    expect(failedEntriesReason([], t)).toBe('')
  })
})
