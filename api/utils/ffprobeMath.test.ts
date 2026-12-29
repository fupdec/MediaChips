import {describe, expect, it} from 'vitest'
import {
  acceptKeyframeHit,
  estimateBitrate,
  findPrimaryVideoStream,
  getStreamDisplayDimensions,
  getStreamPixelAspect,
  getVideoStreamDimensions,
  normalizeFfprobePayload,
  parseFrameRate,
  pickBestKeyframeFromPackets,
  pickBestKeyframePts,
  pickLastPtsFromCsv,
  resolveDurationSeconds,
  resolveStreamFps,
  resolveThumbnailSeekSeconds,
} from './ffprobeMath'

describe('ffprobeMath', () => {
  it('normalizes probe numbers and dimensions', () => {
    const normalized = normalizeFfprobePayload({
      format: {duration: '12.5', bit_rate: '1000', size: '5000'},
      streams: [{codec_type: 'video', width: '1920', height: '1080'}],
    })
    expect(normalized.format.duration).toBe(12.5)
    expect(normalized.format.bit_rate).toBe(1000)
    expect(normalized.format.size).toBe(5000)
    expect(normalized.streams[0].width).toBe(1920)
    expect(getVideoStreamDimensions(normalized)).toEqual({
      width: 1920,
      height: 1080,
      aspectRatio: 1920 / 1080,
    })
  })

  it('treats missing or invalid duration/bitrate as empty', () => {
    const normalized = normalizeFfprobePayload({
      format: {duration: 'N/A', bit_rate: 'N/A'},
      streams: [],
    })
    expect(normalized.format.duration).toBe(0)
    expect(normalized.format.bit_rate).toBeUndefined()
  })

  it('resolves duration from packet PTS when container omits it', () => {
    expect(resolveDurationSeconds(0, 244.7)).toBe(244.7)
    expect(resolveDurationSeconds(12.5, 244.7)).toBe(12.5)
    expect(resolveDurationSeconds(0, 0.2)).toBeNull()
    expect(pickLastPtsFromCsv('1.0\n244.5\n244.7\n')).toBe(244.7)
  })

  it('parses frame rates and estimates bitrate', () => {
    expect(parseFrameRate('1000/33')).toBeCloseTo(30.303, 2)
    expect(parseFrameRate('0/0')).toBeUndefined()
    expect(resolveStreamFps({avg_frame_rate: '1000/33', r_frame_rate: '60/1'})).toBe(30)
    expect(resolveStreamFps({avg_frame_rate: '30010/1000'})).toBe(30)
    expect(resolveStreamFps({avg_frame_rate: '24000/1001'})).toBe(24)
    expect(resolveStreamFps({avg_frame_rate: '1/5'})).toBe(1)
    expect(estimateBitrate(111266266, 244.7)).toBe(Math.round((111266266 * 8) / 244.7))
  })

  it('resolves thumbnail seek and picks keyframes', () => {
    expect(resolveThumbnailSeekSeconds(100, 0.5)).toBe(50)
    expect(resolveThumbnailSeekSeconds(0)).toBe(1)
    expect(pickBestKeyframePts('1.0\n9.5\n10.2\n', 10)).toBe(9.5)
    expect(pickBestKeyframeFromPackets('1.0,K_\n9.5,K_\n8.0,_\n', 10)).toBe(9.5)
    expect(acceptKeyframeHit(0, 10)).toBeNull()
    expect(acceptKeyframeHit(8, 10)).toBe(8)
  })
})

it('ignores embedded cover art when reading video dimensions', () => {
  const streams = [
    {codec_type: 'video', codec_name: 'mjpeg', width: 1280, height: 720, disposition: {attached_pic: 1}},
    {codec_type: 'audio', codec_name: 'aac'},
    {codec_type: 'video', codec_name: 'hevc', width: 3840, height: 2160, disposition: {attached_pic: 0}},
  ]
  expect(findPrimaryVideoStream(streams)?.codec_name).toBe('hevc')
  expect(getVideoStreamDimensions({streams})).toMatchObject({width: 3840, height: 2160})
  // A file whose only picture is the cover still reports it rather than nothing.
  expect(findPrimaryVideoStream([streams[0]!])?.codec_name).toBe('mjpeg')
})

it('swaps width and height for portrait phone clips stored with a 90° rotation', () => {
  const displayMatrix = {codec_type: 'video', width: 1920, height: 1080, side_data_list: [{side_data_type: 'Display Matrix', rotation: -90}]}
  expect(getStreamDisplayDimensions(displayMatrix)).toEqual({width: 1080, height: 1920})
  expect(getVideoStreamDimensions({streams: [displayMatrix]})).toMatchObject({width: 1080, height: 1920})
  expect(getStreamDisplayDimensions({codec_type: 'video', width: 1920, height: 1080, tags: {rotate: '270'}}))
    .toEqual({width: 1080, height: 1920})
  expect(getStreamDisplayDimensions({codec_type: 'video', width: 1920, height: 1080, tags: {rotate: '180'}}))
    .toEqual({width: 1920, height: 1080})
  expect(getStreamDisplayDimensions({codec_type: 'video', width: 1920, height: 1080})).toEqual({width: 1920, height: 1080})
})

it('uses the shown size for anamorphic video', () => {
  const stream = {codec_type: 'video', width: 1440, height: 1080, sample_aspect_ratio: '4:3'}
  expect(getStreamDisplayDimensions(stream)).toEqual({width: 1920, height: 1080})
  expect(getStreamDisplayDimensions({...stream, tags: {rotate: '90'}})).toEqual({width: 1080, height: 1920})
  for (const ratio of [undefined, 'N/A', '0:1', '1:0', '1:1', '1280:1279']) {
    expect(getStreamPixelAspect({...stream, sample_aspect_ratio: ratio})).toBe(1)
  }
})
