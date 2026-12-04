import {mkdtemp, writeFile, rm} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import os from 'node:os'
import path from 'node:path'
import sharp from 'sharp'
import {describe, expect, it} from 'vitest'
import {iterateImages, JOYTAG, normalizeRgb, parseOptions, parseTags, prepareImage, selectTags, verifyFile} from './ai-auto-tagging-poc'

describe('offline AI tagging experiment', () => {
  it('validates thresholds, provider probes and bounded inference settings', () => {
    expect(parseOptions(['--model-dir', '/models', '--', 'image.jpg'])).toMatchObject({threshold: 0.7, repeats: 3, provider: 'cpu'})
    for (const args of [
      ['--threshold', 'NaN'], ['--threshold', '70'], ['--repeats', '0'],
      ['--repeats', '1.5'], ['--threads', '100'], ['--provider', 'auto'], ['--unknown', '1'], ['--model-dir'],
    ]) expect(() => parseOptions(['--help', ...args])).toThrow()
    expect(() => parseOptions([])).toThrow()
  })

  it('maps RGB to normalized NCHW instead of interleaved or BGR data', () => {
    const data = normalizeRgb(Uint8Array.from([255, 0, 128, 0, 255, 64]), 2)
    expect(data[0]).toBeCloseTo((1 - 0.48145466) / 0.26862954)
    expect(data[1]).toBeCloseTo(-0.48145466 / 0.26862954)
    expect(data[2]).toBeCloseTo(-0.4578275 / 0.26130258)
    expect(data[3]).toBeCloseTo((1 - 0.4578275) / 0.26130258)
    expect(data[4]).toBeCloseTo((128 / 255 - 0.40821073) / 0.27577711)
    expect(() => normalizeRgb(new Uint8Array(2), 1)).toThrow()
  })

  it('applies sigmoid to raw ONNX logits exactly once and keeps tag indices', () => {
    const selected = selectTags([0, Math.log(3), -1000, 1000], ['zero', 'three', 'low', 'high'], 0.7)
    expect(selected.map(result => result.tag)).toEqual(['high', 'three'])
    expect(selected[0].score).toBe(1)
    expect(selected[1].score).toBeCloseTo(0.75)
    expect(selectTags([0], ['zero'], 0.5)).toEqual([{tag: 'zero', score: 0.5}])
    expect(() => selectTags([0], [], 0.5)).toThrow()
    expect(() => selectTags([NaN], ['bad'], 0.5)).toThrow()
  })

  it('rejects incomplete or duplicated vocabularies', () => {
    const tags = Array.from({length: JOYTAG.tagCount}, (_, i) => `tag_${i}`)
    expect(parseTags(tags.join('\r\n') + '\n')).toEqual(tags)
    expect(() => parseTags('a\nb')).toThrow()
    tags[1] = tags[0]
    expect(() => parseTags(tags.join('\n'))).toThrow()
  })

  it('verifies hashes even when the file size matches', async () => {
    const directory = await mkdtemp(path.join(os.tmpdir(), 'mc-ai-integrity-'))
    try {
      const file = path.join(directory, 'model')
      await writeFile(file, 'good')
      const expected = {bytes: 4, sha256: createHash('sha256').update('good').digest('hex')}
      await expect(verifyFile(file, expected)).resolves.toBeUndefined()
      await writeFile(file, 'evil')
      await expect(verifyFile(file, expected)).rejects.toThrow('SHA-256')
      await writeFile(file, 'short')
      await expect(verifyFile(file, expected)).rejects.toThrow('size')
    } finally { await rm(directory, {recursive: true, force: true}) }
  })

  it('pads portrait images with white before resizing and reads directory images lazily', async () => {
    const directory = await mkdtemp(path.join(os.tmpdir(), 'mc-ai-image-'))
    try {
      const file = path.join(directory, 'portrait.png')
      await sharp({create: {width: 224, height: 448, channels: 3, background: {r: 0, g: 0, b: 0}}}).png().toFile(file)
      await writeFile(path.join(directory, 'ignore.txt'), 'text')
      const files: string[] = []
      for await (const image of iterateImages([directory])) files.push(image)
      expect(files).toEqual([file])
      const tensor = await prepareImage(file)
      expect(tensor.length).toBe(3 * 448 * 448)
      expect(tensor[0]).toBeCloseTo((1 - 0.48145466) / 0.26862954)
      expect(tensor[224 * 448 + 224]).toBeCloseTo(-0.48145466 / 0.26862954)
    } finally { await rm(directory, {recursive: true, force: true}) }
  })
})
