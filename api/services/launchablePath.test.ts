// @vitest-environment node
import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import {isLaunchablePath, mayLaunchProgram} from './launchablePath'

describe('mayLaunchProgram', () => {
  let dir = ''
  const file = (name: string) => {
    const target = path.join(dir, name)
    fs.writeFileSync(target, '')
    return target
  }

  beforeEach(() => {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mediachips-launch-'))
  })
  afterEach(() => {
    fs.rmSync(dir, {recursive: true, force: true})
  })

  it('lets media files and folders open', () => {
    expect(mayLaunchProgram(file('clip.mp4'))).toBe(false)
    expect(mayLaunchProgram(dir)).toBe(false)
    expect(mayLaunchProgram(path.join(dir, 'missing.mp4'))).toBe(false)
  })

  it('catches scripts and files without an extension', () => {
    expect(mayLaunchProgram(file('run.command'))).toBe(true)
    expect(mayLaunchProgram(file('tool'))).toBe(true)
  })

  it.skipIf(process.platform === 'win32')('follows a symlink with a harmless name', () => {
    const link = path.join(dir, 'clip.mp4')
    fs.symlinkSync(file('run.command'), link)
    expect(mayLaunchProgram(link)).toBe(true)
  })

  it('ignores trailing dots and spaces, which Windows drops', () => {
    expect(isLaunchablePath('C:\\Users\\me\\run.bat. ')).toBe(true)
  })
})
