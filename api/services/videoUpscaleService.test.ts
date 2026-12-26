import fs from 'fs'
import os from 'os'
import path from 'path'
import {afterEach, describe, expect, it} from 'vitest'
import {buildUpscaleDecoderArgs, buildUpscaleEncoderArgs, buildUpscaleSingleFrameArgs, removeStaleUpscaleWork, startVideoUpscale, uniqueUpscaleOutput} from './videoUpscaleService'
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
    expect(args).not.toContain('-ss')
  })

  it('seeks on the input for a trial window', () => {
    const args = buildUpscaleDecoderArgs({source: '/v/in.mkv', width: 640, height: 480, frameRate: '25', window: {startSeconds: 47.5, durationSeconds: 5}})
    expect(args.slice(args.indexOf('-ss'), args.indexOf('-i') + 2)).toEqual(['-ss', '47.500', '-t', '5.000', '-i', '/v/in.mkv'])
  })
})

describe('buildUpscaleSingleFrameArgs', () => {
  it('extracts a single PNG frame at the requested timestamp', () => {
    const args = buildUpscaleSingleFrameArgs({source: '/v/in.mkv', width: 640, height: 480, timestampSeconds: 12.5, output: '/tmp/in.png'})
    expect(args.slice(args.indexOf('-ss'), args.indexOf('-i') + 2)).toEqual(['-ss', '12.500', '-i', '/v/in.mkv'])
    expect(args).toEqual(expect.arrayContaining(['-frames:v', '1', '-c:v', 'png', '/tmp/in.png']))
    expect(args[args.indexOf('-vf') + 1]).toBe('scale=640:480:flags=bicubic')
  })

  it('omits -ss when extracting from the start', () => {
    const args = buildUpscaleSingleFrameArgs({source: '/v/in.mkv', width: 640, height: 480, timestampSeconds: 0, output: '/tmp/in.png'})
    expect(args).not.toContain('-ss')
  })
})

describe('buildUpscaleEncoderArgs', () => {
  it('reads frames from stdin, takes audio from the source and writes MP4', () => {
    const args = buildUpscaleEncoderArgs({source: '/v/in.mkv', output: '/v/out.part', width: 1280, height: 960, frameRate: '25', codec: 'h264'})
    expect(args.slice(args.indexOf('-s'), args.indexOf('-s') + 2)).toEqual(['-s', '1280x960'])
    expect(args).toEqual(expect.arrayContaining(['-i', 'pipe:0', '-i', '/v/in.mkv', '-map', '0:v:0', '-map', '1:a?', '-c:a', 'aac']))
    expect(args.slice(-3)).toEqual(['-f', 'mp4', '/v/out.part'])
  })

  it('cuts the audio of the source to the same trial window', () => {
    const args = buildUpscaleEncoderArgs({source: '/v/in.mkv', output: 'o', width: 2, height: 2, frameRate: '25', codec: 'h264', window: {startSeconds: 10, durationSeconds: 2}})
    const source = args.lastIndexOf('/v/in.mkv')
    expect(args.slice(source - 5, source + 1)).toEqual(['-ss', '10.000', '-t', '2.000', '-i', '/v/in.mkv'])
    expect(args.indexOf('-ss')).toBeGreaterThan(args.indexOf('pipe:0'))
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

  it('names trial exports apart from full results', () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upscale-'))
    tempDirs.push(dir)
    expect(uniqueUpscaleOutput(dir, path.join(dir, 'tape.avi'), 2, 30)).toBe(path.join(dir, 'tape_AI_x2_preview_30s.mp4'))
  })
})

describe('removeStaleUpscaleWork', () => {
  it('removes only work folders that no run has touched for a day', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-upscale-'))
    tempDirs.push(root)
    fs.mkdirSync(path.join(root, 'crashed', 'out'), {recursive: true})
    fs.mkdirSync(path.join(root, 'running'))
    const old = new Date(Date.now() - 25 * 60 * 60 * 1000)
    fs.utimesSync(path.join(root, 'crashed'), old, old)
    await removeStaleUpscaleWork(root)
    expect(fs.readdirSync(root)).toEqual(['running'])
    await expect(removeStaleUpscaleWork(path.join(root, 'missing'))).resolves.toBeUndefined()
  })
})

describe('startVideoUpscale', () => {
  const db = {} as ApiDb

  it('rejects unsupported options before queuing', () => {
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'fast', scale: 5 as never, codec: 'h264'})).toThrow('Unsupported upscale factor')
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'fast', scale: 2, codec: 'h264', destination: 'relative'})).toThrow('absolute')
    expect(() => startVideoUpscale(db, [], {mode: 'fast', scale: 2, codec: 'h264'})).toThrow('At least one video')
  })

  it('needs a valid model name in custom mode', () => {
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'custom', scale: 2, codec: 'h264'})).toThrow('Choose a custom model')
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'custom', customModel: '../x', scale: 2, codec: 'h264'})).toThrow('Choose a custom model')
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'catalog', scale: 2, codec: 'h264'})).toThrow('Choose an upscale model')
    expect(() => startVideoUpscale(db, [{id: 1, path: '/v/a.mp4'}], {mode: 'catalog', catalogModel: 'nope', scale: 2, codec: 'h264'})).toThrow('Choose an upscale model')
  })

  it('takes a trial export of one video and only of an offered length', () => {
    const items = [{id: 1, path: '/v/a.mp4'}, {id: 2, path: '/v/b.mp4'}]
    expect(() => startVideoUpscale(db, items.slice(0, 1), {mode: 'fast', scale: 2, codec: 'h264', preview: 3 as never})).toThrow('trial export length')
    expect(() => startVideoUpscale(db, items, {mode: 'fast', scale: 2, codec: 'h264', preview: 5})).toThrow('one video')
  })
})
