import fs from 'fs'
import os from 'os'
import path from 'path'
import sharp from 'sharp'
import type {IAudioMetadata} from 'music-metadata'
import {afterEach, describe, expect, it} from 'vitest'
import {
  readAudioFileMetadata,
  readEmbeddedAudioCover,
  toAudioMetadataResult,
  toFfmpegCodecName,
} from './audioFileMetadata'

/** A silent mono 16-bit PCM WAV of the given length. */
function silentWav(seconds: number, sampleRate = 8000): Buffer {
  const data = Buffer.alloc(seconds * sampleRate * 2)
  const header = Buffer.alloc(44)
  header.write('RIFF', 0)
  header.writeUInt32LE(36 + data.length, 4)
  header.write('WAVE', 8)
  header.write('fmt ', 12)
  header.writeUInt32LE(16, 16)
  header.writeUInt16LE(1, 20)
  header.writeUInt16LE(1, 22)
  header.writeUInt32LE(sampleRate, 24)
  header.writeUInt32LE(sampleRate * 2, 28)
  header.writeUInt16LE(2, 32)
  header.writeUInt16LE(16, 34)
  header.write('data', 36)
  header.writeUInt32LE(data.length, 40)
  return Buffer.concat([header, data])
}

function metadataOf(format: Partial<IAudioMetadata['format']>, common: Partial<IAudioMetadata['common']> = {}) {
  return {format, common, native: {}, quality: {warnings: []}} as unknown as IAudioMetadata
}

describe('toFfmpegCodecName', () => {
  it.each([
    [{codec: 'MPEG 1 Layer 3'}, 'mp3'],
    [{codec: 'MPEG 2 Layer 2'}, 'mp2'],
    [{codec: 'MPEG-4/AAC'}, 'aac'],
    [{codec: 'ALAC'}, 'alac'],
    [{codec: 'FLAC'}, 'flac'],
    [{codec: 'Opus'}, 'opus'],
    [{codec: 'Vorbis I'}, 'vorbis'],
    [{codec: 'Windows Media Audio 9.1'}, 'wmav2'],
    [{codec: 'Windows Media Audio 9 Lossless'}, 'wmalossless'],
    [{codec: 'AC-3'}, 'ac3'],
    [{codec: 'E-AC-3'}, 'eac3'],
    [{codec: 'PCM', container: 'WAVE', bitsPerSample: 16}, 'pcm_s16le'],
    [{codec: 'PCM', container: 'WAVE', bitsPerSample: 24}, 'pcm_s24le'],
    [{codec: 'PCM', container: 'WAVE', bitsPerSample: 8}, 'pcm_u8'],
    [{codec: 'PCM', container: 'AIFF', bitsPerSample: 16}, 'pcm_s16be'],
    [{codec: 'PCM', container: 'AIFF', bitsPerSample: 8}, 'pcm_s8'],
    [{codec: '32-bit floating point IEEE 32-bit float', container: 'AIFF-C', bitsPerSample: 32}, 'pcm_f32be'],
    [{codec: 'MPEGLAYER3', container: 'WAVE'}, 'mp3'],
    [{codec: 'ADPCM', container: 'WAVE', bitsPerSample: 4}, 'adpcm_ms'],
    [{codec: 'IMA ADPCM', container: 'WAVE', bitsPerSample: 4}, 'adpcm_ima_wav'],
  ])('maps %o to %s', (format, expected) => {
    expect(toFfmpegCodecName(format)).toBe(expected)
  })

  it('keeps an unknown codec lower-cased and returns undefined without one', () => {
    expect(toFfmpegCodecName({codec: 'Some Codec'})).toBe('some codec')
    expect(toFfmpegCodecName({})).toBeUndefined()
  })
})

describe('toAudioMetadataResult', () => {
  it('maps duration, bitrate, codec and tags', () => {
    const result = toAudioMetadataResult(metadataOf(
      {duration: 215.7, bitrate: 320000.4, codec: 'MPEG 1 Layer 3'},
      {title: ' Song ', artist: 'Band', album: 'Record'},
    ))
    expect(result).toEqual({duration: 215, bitrate: 320000, codec: 'mp3', title: 'Song', artist: 'Band', album: 'Record'})
  })

  it('joins separate artist values with a semicolon, as ffprobe does', () => {
    const result = toAudioMetadataResult(metadataOf({duration: 10}, {artist: 'Artist One', artists: ['Artist One', 'Artist Two']}))
    expect(result?.artist).toBe('Artist One;Artist Two')
  })

  it('rejoins an ID3v2.3 artist which was split on the slash', () => {
    const result = toAudioMetadataResult(metadataOf({duration: 10, tagTypes: ['ID3v2.3', 'ID3v1']}, {artist: 'AC', artists: ['AC', 'DC']}))
    expect(result?.artist).toBe('AC/DC')
  })

  it('keeps an artist credit as written', () => {
    const result = toAudioMetadataResult(metadataOf({duration: 10}, {artist: 'Beth Hart & Joe Bonamassa', artists: ['Beth Hart', 'Joe Bonamassa']}))
    expect(result?.artist).toBe('Beth Hart & Joe Bonamassa')
  })

  it('falls back to the album artist and leaves missing tags null', () => {
    const result = toAudioMetadataResult(metadataOf({duration: 10}, {albumArtist: 'Various', title: '  '}))
    expect(result).toMatchObject({duration: 10, title: null, artist: 'Various', album: null, bitrate: undefined})
  })

  it('returns null without a usable duration, so ffprobe is tried', () => {
    expect(toAudioMetadataResult(metadataOf({}))).toBeNull()
    expect(toAudioMetadataResult(metadataOf({duration: 0.5}))).toBeNull()
  })
})

describe('reading files', () => {
  const dirs: string[] = []

  afterEach(() => {
    for (const dir of dirs.splice(0)) {
      fs.rmSync(dir, {recursive: true, force: true})
    }
  })

  function tempFile(name: string, content: Buffer) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-audio-metadata-'))
    dirs.push(dir)
    const file = path.join(dir, name)
    fs.writeFileSync(file, content)
    return file
  }

  it('reads duration, codec and tags of a tagged WAV, and its embedded cover', async () => {
    const file = tempFile('song.wav', silentWav(3))
    const png = await sharp({create: {width: 400, height: 400, channels: 3, background: '#c00'}}).png().toBuffer()
    const {updateFile} = await import('music-metadata')
    await updateFile(file, {
      title: 'Song',
      artist: 'Band',
      album: 'Record',
      picture: [{format: 'image/png', data: png, type: 'Cover (front)'}],
    })

    expect(await readAudioFileMetadata(file)).toEqual({
      duration: 3,
      bitrate: 128000,
      codec: 'pcm_s16le',
      title: 'Song',
      artist: 'Band',
      album: 'Record',
    })

    const cover = await readEmbeddedAudioCover(file)
    expect(cover?.format).toBe('image/png')
    expect(Buffer.from(cover!.data).equals(png)).toBe(true)
  })

  it('returns no cover for a file without a picture', async () => {
    const file = tempFile('plain.wav', silentWav(2))
    expect(await readEmbeddedAudioCover(file)).toBeNull()
  })

  it('returns null or rejects when it has no duration to give, so the caller falls back to ffprobe', async () => {
    expect(await readAudioFileMetadata(tempFile('short.wav', silentWav(0)))).toBeNull()
    expect(await readAudioFileMetadata(tempFile('noise.mp3', Buffer.from('not audio')))).toBeNull()
    await expect(readAudioFileMetadata(tempFile('noise.dat', Buffer.from('not audio')))).rejects.toThrow()
  })
})
