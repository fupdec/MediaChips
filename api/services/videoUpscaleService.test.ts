import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import {buildUpscaleDecoderArgs, buildUpscaleEncoderArgs, startVideoUpscale, uniqueUpscaleOutput} from './videoUpscaleService'
import type {ApiDb} from '../types/db'

const tempDirs: string[] = []
afterEach(() => {
  for (const dir of tempDirs.splice(0)) fs.rmSync(dir, {recursive: true, force: true})
})

describe('buildUpscaleDecoderArgs', () => {
  it('decodes the primary video stream to raw RGB at a constant rate', () => {
    const args = buildUpscaleDecoderArgs({source: '/v/in.mkv', width: 640, height: 480, frameRate: '30000/1001'})
    expect(args).toEqual(expect.arrayContaining(['-map', '0:V:0', '-an', '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1']))
    expect(args[args.indexOf('-vf') + 1]).toBe('scale=640:480:flags=bicubic,format=rgb24')
    expect(args[args.indexOf('-r') + 1]).toBe('30000/1001')
  })
})

describe('buildUpscaleEncoderArgs', () => {
  it('reads frames from stdin, takes audio from the source and writes MP4', () => {
    const args = buildUpscaleEncoderArgs({source: '/v/in.mkv', output: '/v/out.part', width: 1280, height: 960, frameRate: '25', codec: 'h264'})
    expect(args.slice(args.indexOf('-s'), args.indexOf('-s') + 2)).toEqual(['-s', '1280x960'])
    expect(args).toEqual(expect.arrayContaining(['-i', 'pipe:0', '-i', '/v/in.mkv', '-map', '0:v:0', '-map', '1:a?', '-c:a', 'aac']))
    expect(args.slice(-3)).toEqual(['-f', 'mp4', '/v/out.part'])
  })

  it('tags HEVC as hvc1 for Apple players', () => {
    const args = buildUpscaleEncoderArgs({source: 's', output: 'o', width: 2, height: 2, frameRate: '25', codec: 'hevc'})
    expect(args.slice(args.indexOf('-tag:v'), args.indexOf('-tag:v') + 2)).toEqual(['-tag:v', 'hvc1'])
  })
})

describe('uniqueUpscaleOutput', () => {
  it('never reuses an existing file name', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upscale-'))
    tempDirs.push(dir)
    const source = path.join(dir, 'tape.avi')
    expect(uniqueUpscaleOutput(dir, source, 2)).toBe(path.join(dir, 'tape_AI_x2.mp4'))
    fs.writeFileSync(path.join(dir, 'tape_AI_x2.mp4'), '')
    expect(uniqueUpscaleOutput(dir, source, 2)).toBe(path.join(dir, 'tape_AI_x2_2.mp4'))
  })
})

describe('startVideoUpscale', () => {
  const db = {} as ApiDb

  it('rejects unsupported options before queuing', () => {
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'fast', scale: 5 as never, codec: 'h264'})).toThrow('Unsupported upscale factor')
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'fast', scale: 2, codec: 'h264', destination: 'relative'})).toThrow('absolute')
    expect(() => startVideoUpscale(db, [], {mode: 'fast', scale: 2, codec: 'h264'})).toThrow('At least one video')
  })
})
