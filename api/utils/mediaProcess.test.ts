import {expect, it, vi} from 'vitest'
import {spawn} from 'child_process'
import {diagnosticTail, spawnMediaProcess} from './mediaProcess'

vi.mock('child_process', () => ({spawn: vi.fn()}))

it('limits jobs without cutting off playback', () => {
  for (const mode of ['job', 'stream', 'player'] as const) {
    spawnMediaProcess('binary', ['a b'], mode)
    expect(spawn).toHaveBeenLastCalledWith('binary', ['a b'], expect.objectContaining({
      shell: false,
      ...mode === 'player' ? {detached: true, stdio: 'ignore'} : {timeout: mode === 'job' ? 86400000 : 0},
    }))
  }
})

it('retains only the latest diagnostics', () => {
  expect(diagnosticTail('a'.repeat(65536), 'end')).toBe('a'.repeat(65533) + 'end')
})
