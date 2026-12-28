import {describe, expect, it} from 'vitest'
import {
  buildPreviewContainerClasses,
  buildPreviewHostClasses,
  getPlaybackTimelinePercent,
  getProgressPosition,
  resolveHoverMode,
} from './useItemPreviewDisplay'

describe('resolveHoverMode', () => {
  it('prefers local playback, then saved frames, then the static thumbnail', () => {
    expect(resolveHoverMode('video', true, true)).toBe('video')
    expect(resolveHoverMode('video', false, true)).toBe('timeline')
    expect(resolveHoverMode('video', false, false)).toBe('none')
  })

  it('respects frame-only and disabled previews', () => {
    expect(resolveHoverMode('timeline', true, false)).toBe('timeline')
    expect(resolveHoverMode('none', true, true)).toBe('none')
    expect(resolveHoverMode('none', false, true)).toBe('none')
  })
})

describe('buildPreviewHostClasses', () => {
  it('includes host variant and missing-file flag', () => {
    expect(buildPreviewHostClasses('embedded', false)).toEqual([
      'video-preview-host',
      'video-preview-host--embedded',
      {'no-file': true},
    ])
  })
})

describe('buildPreviewContainerClasses', () => {
  const base = {
    isHovered: false,
    isBigPreviewActive: false,
    isBigPreviewCollapsing: false,
    isShrinking: false,
    showVideoPreview: false,
    showTimelinePreview: false,
    hoverPreviewReady: true,
    hoverPreviewPending: false,
    isFullscreenBigPreview: false,
    isVideoPreviewEnabled: true,
    isGridExpanding: false,
    isGridCollapsing: false,
    collapsePreviewFading: false,
    bigPreviewSize: 'full_height' as const,
  }

  it('marks hover-ready when not fullscreen', () => {
    expect(buildPreviewContainerClasses(base)['is-hover-preview-ready']).toBe(true)
  })

  it('keeps hover-ready class during fullscreen big preview', () => {
    expect(buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      hoverPreviewReady: true,
    })['is-hover-preview-ready']).toBe(true)
  })

  it('clears pending class during fullscreen so cinema stays opaque', () => {
    expect(buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      hoverPreviewPending: true,
    })['is-hover-preview-pending']).toBe(false)
  })

  it('marks pending only while seeking before first reveal', () => {
    expect(buildPreviewContainerClasses({
      ...base,
      hoverPreviewReady: false,
      hoverPreviewPending: true,
    })['is-hover-preview-pending']).toBe(true)
    expect(buildPreviewContainerClasses({
      ...base,
      hoverPreviewReady: false,
      hoverPreviewPending: false,
    })['is-hover-preview-pending']).toBe(false)
  })

  it('applies size class only for stable fullscreen', () => {
    const classes = buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      bigPreviewSize: 'half',
    })
    expect(classes['big-preview-size-half']).toBe(true)
    expect(classes['video-preview-container--expanded']).toBe(true)
  })

  it('skips size class while collapsing', () => {
    const classes = buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      isGridCollapsing: true,
      bigPreviewSize: 'half',
    })
    expect(classes['big-preview-size-half']).toBeUndefined()
  })

  it('hides cinema chrome only in settled fullscreen', () => {
    expect(buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      chromeHidden: true,
    })['video-preview-container--chrome-hidden']).toBe(true)
    expect(buildPreviewContainerClasses({
      ...base,
      isFullscreenBigPreview: true,
      isGridExpanding: true,
      chromeHidden: true,
    })['video-preview-container--chrome-hidden']).toBe(false)
    expect(buildPreviewContainerClasses({
      ...base,
      chromeHidden: true,
    })['video-preview-container--chrome-hidden']).toBe(false)
  })
})

describe('progress helpers', () => {
  it('maps progress to right-offset position', () => {
    expect(getProgressPosition(25, 100)).toBe('75%')
    expect(getProgressPosition(0, 0)).toBe('100%')
  })

  it('clamps timeline percent', () => {
    expect(getPlaybackTimelinePercent(50, 100)).toBe(50)
    expect(getPlaybackTimelinePercent(150, 100)).toBe(100)
    expect(getPlaybackTimelinePercent(10, 0)).toBe(0)
  })
})
