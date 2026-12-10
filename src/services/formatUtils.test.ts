import { describe, it, expect } from 'vitest'
import {
  getReadableDuration,
  getReadableFileSize,
  getTextColor,
  getTagChipTextColor,
  getTagChipTextStyle,
  getHoverPreviewDimensions,
  getTagHoverPreviewDimensions,
  highlightGlobalSearchText,
  textMatchesGlobalSearchQuery,
  formatFilterDateDisplay,
  getReadableVideoHeight,
  getReadableBitrate,
  appIntlLocale,
  getReadableVideoQuality,
  getVideoQualityTone,
} from '@/services/formatUtils'

describe('formatUtils', () => {
  it('formats duration as hh:mm:ss', () => {
    expect(getReadableDuration(65)).toBe('01:05')
    expect(getReadableDuration(3661)).toBe('01:01:01')
  })

  it('formats file sizes', () => {
    expect(getReadableFileSize(500)).toBe('500 B')
    expect(getReadableFileSize(1023)).toBe('1023 B')
    expect(getReadableFileSize(1024)).toBe('1.00 KB')
    expect(getReadableFileSize(2048)).toBe('2.00 KB')
    expect(getReadableFileSize(1_000_001)).toBe('976.56 KB')
    expect(getReadableFileSize(1024 * 1024 * 1.5)).toBe('1.50 MB')
    expect(getReadableFileSize(1024 ** 3 - 1)).toBe('1.00 GB')
    expect(getReadableFileSize(5 * 1024 ** 4)).toBe('5.00 TB')
    expect(getReadableFileSize(2048, true)).toEqual({number: '2.00', text: 'KB'})
  })

  it('detects dark text on dark backgrounds', () => {
    expect(getTextColor('#000000')).toBe('white')
    expect(getTextColor('#ffffff')).toBe('black')
    // Short hex must expand — otherwise #fff was treated as dark and got white text.
    expect(getTextColor('#fff')).toBe('black')
    expect(getTextColor('#fff', true)).toBe('#424242')
  })

  it('forces tag chip text color only for filled variants', () => {
    expect(getTagChipTextColor('#e91e63', 'flat')).toBe('white')
    expect(getTagChipTextColor('#e91e63', 'elevated')).toBe('white')
    expect(getTagChipTextColor('#e91e63', 'tonal')).toBeUndefined()
    expect(getTagChipTextColor('#e91e63', 'outlined')).toBeUndefined()
    expect(getTagChipTextStyle('#fff', 'outlined')).toEqual({color: '#424242'})
    expect(getTagChipTextStyle('#e91e63', 'tonal')).toBeUndefined()
  })

  it('calculates hover preview dimensions', () => {
    expect(getHoverPreviewDimensions(1920, 1080)).toEqual({
      previewWidth: 180,
      previewHeight: 101,
    })
  })

  it('uses tag meta aspect ratio for non-avatar hover thumbs', () => {
    expect(getTagHoverPreviewDimensions('main', 2)).toEqual({
      previewWidth: 180,
      previewHeight: 90,
    })
    expect(getTagHoverPreviewDimensions('avatar', 2)).toEqual({
      previewWidth: 180,
      previewHeight: 180,
    })
  })

  it('highlights contiguous global search queries', () => {
    expect(highlightGlobalSearchText('Piss Shower', 'piss s')).toContain(
      '<mark class="global-search__hl">Piss S</mark>hower',
    )
  })

  it('highlights global search token prefixes when query is split', () => {
    const html = highlightGlobalSearchText('sybil piss in mouth', 'piss s')
    expect(html).toContain('<mark class="global-search__hl">s</mark>ybil')
    expect(html).toContain('<mark class="global-search__hl">piss</mark>')
    expect(textMatchesGlobalSearchQuery('sybil piss in mouth', 'piss s')).toBe(true)
    expect(textMatchesGlobalSearchQuery('Piss Shower', 'piss s')).toBe(true)
  })

  it('formats filter dates for display without changing storage shape', () => {
    expect(formatFilterDateDisplay('2024-03-15', 'en')).toMatch(/March/)
    expect(formatFilterDateDisplay('2024-03-15', 'ru')).toMatch(/марта|март/i)
    expect(formatFilterDateDisplay('2024-03-15', 'cn')).toMatch(/2024/)
    expect(formatFilterDateDisplay(null)).toBe('')
    expect(formatFilterDateDisplay('not-a-date')).toBe('not-a-date')
  })
})

describe('video resolution labels', () => {
  it.each([
    [3840, 2160, 'UHD', 'uhd', '4K'],
    [3840, 1600, 'UHD', 'uhd', '4K'],
    [2560, 1440, 'FHD', 'fhd', '1440p'],
    [1920, 1080, 'FHD', 'fhd', '1080p'],
    [1920, 800, 'FHD', 'fhd', '1080p'],
    [1440, 1080, 'FHD', 'fhd', '1080p'],
    [1280, 720, 'HD', 'hd', '720p'],
    [854, 480, 'SD', 'sd', '480p'],
    [1080, 1920, 'Vert', 'fhd', '1080p'],
    [720, 1280, 'Vert', 'hd', '720p'],
    [2160, 3840, 'Vert', 'uhd', '4K'],
    [480, 854, 'Vert', 'sd', '480p'],
  ])('%ix%i -> %s / %s / %s', (width, height, quality, tone, label) => {
    expect(getReadableVideoQuality(width, height)).toBe(quality)
    expect(getVideoQualityTone(width, height)).toBe(tone)
    expect(getReadableVideoHeight(width, height)).toBe(label)
  })
})

describe('getReadableBitrate', () => {
  it.each([
    [1_500_000, '1.5 Mbps'],
    [8_000_000, '8 Mbps'],
    [24_600_000, '25 Mbps'],
    [800_000, '800 Kbps'],
    [999_999, '1000 Kbps'],
    [128, '128 bps'],
  ])('%i -> %s', (value, label) => {
    expect(getReadableBitrate(value)).toBe(label)
  })
})

describe('appIntlLocale', () => {
  it('maps app locale codes to Intl tags and leaves unknown ones to the runtime', () => {
    expect(appIntlLocale('cn')).toBe('zh-CN')
    expect(appIntlLocale('tw')).toBe('zh-TW')
    expect(appIntlLocale('pt')).toBe('pt-BR')
    expect(appIntlLocale('ru')).toBe('ru')
    expect(appIntlLocale('xx')).toBeUndefined()
    expect(appIntlLocale(null)).toBeUndefined()
  })
})
