import {describe, expect, it} from 'vitest'
import {currentSettingsSection, settingsContents} from './settingsContents'
import type {SettingsSearchItem} from './settingsNavigation'

const item = (section: string, tab = 'general'): SettingsSearchItem => ({section, tab, title: section, category: tab, terms: []})

describe('settingsContents', () => {
  it('follows page order and excludes legacy aliases and other tabs', () => {
    expect(settingsContents([item('login'), item('general_app'), item('locale'), item('behavior'), item('about', 'about')], 'general').map(item => item.section))
      .toEqual(['locale', 'behavior', 'login'])
  })
  it('only includes available sections and hides non-demo general controls', () => {
    expect(settingsContents([item('locale'), item('login')], 'general', true).map(item => item.section)).toEqual(['locale'])
    expect(settingsContents([item('marker_moments', 'processing')], 'processing').map(item => item.section)).toEqual(['marker_moments'])
  })
  it('orders maintenance destinations into data, images and cleanup groups', () => {
    const data = [
      'video_codec_backfill', 'media_created_backfill',
      'fingerprint_backfill', 'visual_hash_backfill',
      'clip_embedding_backfill', 'detect_faces',
    ]
    const images = ['generate_video_images', 'generate_video_grids', 'generate_image_thumbs', 'tag_image_ai_upscale']
    const cleanup = ['clear_generated', 'library_reset']
    const order = ['library_health_guide', ...data, ...images, ...cleanup]
    const entries = settingsContents([...order].reverse().map(key => item(key, 'maintenance')), 'maintenance')
    expect(entries.map(item => item.section)).toEqual(order)
    expect(entries.map(item => item.groupTitleKey)).toEqual([
      undefined,
      ...data.map(() => 'settingsLayout.maintenance_data_analysis'),
      ...images.map(() => 'settingsLayout.maintenance_images'),
      ...cleanup.map(() => 'settingsLayout.maintenance_cleanup'),
    ])
    expect(settingsContents([item('library_health_guide', 'maintenance')], 'maintenance')[0]?.groupTitleKey).toBeUndefined()
    expect(settingsContents([], 'maintenance')).toEqual([])
  })
  it('groups files, paths and duplicates in page order', () => {
    const paths = ['find_missing', 'change_root', 'bulk_paths', 'detach_copies']
    const copies = ['copy_discovery', 'source_mapping', 'find_duplicates', 'duplicate_options', 'duplicate_merge', 'duplicate_verification', 'duplicate_automation', 'file_fingerprints']
    const order = ['file_availability', ...paths, ...copies]
    const entries = settingsContents([...order].reverse().map(key => item(key, 'copies')), 'copies')
    expect(entries.map(entry => entry.section)).toEqual(order)
    expect(entries.map(entry => entry.groupTitleKey)).toEqual([
      undefined,
      ...paths.map(() => 'settingsLayout.copies_paths_group'),
      ...copies.slice(0, 3).map(() => 'settingsLayout.copies_duplicates_group'),
      'duplicateSimilarity.levelsTitle',
      'duplicateSimilarity.afterMerge',
      ...copies.slice(5).map(() => 'duplicateSimilarity.reliabilityTitle'),
    ])
    expect(settingsContents(order.map(key => item(key, 'copies')), 'maintenance')).toEqual([])
  })
  it('orders remaining processing sections and leaves them ungrouped', () => {
    const entries = settingsContents([
      item('marker_moments', 'processing'), item('upscale_models', 'processing'),
      item('automatic_image_tags', 'processing'),
    ], 'processing')
    expect(entries.map(entry => entry.section)).toEqual([
      'automatic_image_tags', 'upscale_models', 'marker_moments',
    ])
    expect(entries.every(entry => entry.groupTitleKey === undefined)).toBe(true)
    expect(settingsContents([item('locale')], 'general')[0]?.groupTitleKey).toBeUndefined()
  })
  it('includes contributed plugin panels and processing destinations', () => {
    expect(settingsContents([item('plugins_list', 'plugins'), item('custom-panel', 'plugins')], 'plugins')).toHaveLength(2)
    expect(settingsContents([item('upscale_models', 'processing')], 'processing')[0]?.section).toBe('upscale_models')
  })
})


describe('currentSettingsSection', () => {
  it('tracks the heading crossing the reading line in either scroll direction', () => {
    expect(currentSettingsSection([{section: 'first', top: -200}, {section: 'second', top: 25}])).toBe('first')
    expect(currentSettingsSection([{section: 'first', top: -201}, {section: 'second', top: 24}])).toBe('second')
    expect(currentSettingsSection([{section: 'first', top: -100}, {section: 'second', top: 125}])).toBe('first')
  })
  it('uses DOM geometry rather than index order and handles the start and bottom', () => {
    const entries = [{section: 'last', top: 300}, {section: 'first', top: 80}]
    expect(currentSettingsSection(entries)).toBe('first')
    expect(currentSettingsSection(entries, true)).toBe('last')
    expect(currentSettingsSection([])).toBe('')
    expect(currentSettingsSection([], true)).toBe('')
  })
})
