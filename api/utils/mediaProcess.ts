import {spawn} from 'child_process'

export function spawnMediaProcess(binary: string, args: string[], mode: 'job' | 'stream' | 'player') {
  const common = {shell: false, windowsHide: true}
  if (mode === 'player') return spawn(binary, args, {...common, detached: true, stdio: 'ignore'})
  return spawn(binary, args, {...common, stdio: ['ignore', 'pipe', 'pipe'],
    timeout: mode === 'job' ? 24 * 60 * 60 * 1000 : 0, killSignal: 'SIGKILL'})
}

export function diagnosticTail(previous: string, chunk: string): string {
  return (previous + chunk).slice(-65536)
}
