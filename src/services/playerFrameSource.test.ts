import {beforeEach, expect, it, vi} from 'vitest'
import {checkFileExists} from '@/services/fileService'
import {needsPlayerFrame} from './playerFrameSource'

vi.mock('@/services/fileService', () => ({checkFileExists: vi.fn()}))
beforeEach(() => { vi.mocked(checkFileExists).mockReset() })

it.each([
  ['an unmounted file that plays from a copy', '/Volumes/nas/a.avi', true, false, true],
  ['a present file with copies', '/Volumes/nas/a.avi', true, true, false],
  ['a missing file without copies', '/Volumes/nas/a.avi', false, false, false],
  ['a NAS card', 'nas://11111111-1111-4111-8111-111111111111/a.avi', false, true, true],
])('%s', async (_name, path, hasCopies, exists, expected) => {
  vi.mocked(checkFileExists).mockResolvedValue(exists)
  expect(await needsPlayerFrame({path, hasCopies})).toBe(expected)
})
