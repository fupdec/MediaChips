#!/usr/bin/env node
/**
 * Sample RSS / private memory of a backend PID (macOS ps).
 */
import { spawnSync } from 'node:child_process'

export function sampleProcessMemory(pid) {
  if (process.platform !== 'darwin') {
    return { pid, platform: process.platform, note: 'RSS sampling implemented for darwin only' }
  }
  const out = spawnSync('ps', ['-o', 'rss=,ppid=,command=', '-p', String(pid)], { encoding: 'utf8' })
  if (out.status !== 0) return { pid, error: out.stderr?.trim() || 'ps failed' }
  const line = out.stdout.trim()
  const m = /^(\d+)\s+(\d+)\s+(.*)$/.exec(line)
  if (!m) return { pid, raw: line }
  const rssKb = Number(m[1])
  return {
    pid,
    rssMb: Math.round((rssKb / 1024) * 10) / 10,
    ppid: Number(m[2]),
    command: m[3],
  }
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith('bench-process.mjs')) {
  const pid = Number(process.argv[2])
  if (!pid) {
    console.error('Usage: bench-process.mjs <pid>')
    process.exit(1)
  }
  console.log(JSON.stringify(sampleProcessMemory(pid), null, 2))
}