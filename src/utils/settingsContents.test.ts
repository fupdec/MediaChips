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
  it('orders maintenance destinations by view and then by section order', () => {
    const order = [
      'library_health_guide', 'find_missing', 'bulk_paths',
      'find_duplicates', 'copy_discovery', 'visual_hash_backfill', 'fingerprint_backfill', 'duplicate_options',
      'generate_video_images', 'generate_video_grids', 'generate_image_thumbs', 'tag_image_ai_upscale',
      'video_codec_backfill', 'media_created_backfill', 'clip_embedding_backfill', 'detect_faces', 'clear_generated', 'library_reset',
    ]
    expect(settingsContents([...order].reverse().map(key => item(key, 'maintenance')), 'maintenance').map(item => item.section)).toEqual(order)
  })
  it('labels maintenance sections by their tab and leaves other categories ungrouped', () => {
    const entries = settingsContents([
      item('detect_faces', 'maintenance'), item('bulk_paths', 'maintenance'),
      item('find_missing', 'maintenance'), item('clear_generated', 'maintenance'),
      item('library_health_guide', 'maintenance'), item('copy_discovery', 'maintenance'),
    ], 'maintenance')
    expect(entries.map(entry => entry.groupTitleKey)).toEqual([
      'maintenanceView.overview', 'maintenanceView.missing', 'maintenanceView.missing',
      'maintenanceView.duplicates', 'maintenanceView.faces', 'settingsLayout.maintenance_cleanup',
    ])
    expect(settingsContents([item('locale')], 'general')[0]?.groupTitleKey).toBeUndefined()
    expect(settingsContents([], 'maintenance')).toEqual([])
  })
  it('includes contributed plugin panels and maintenance destinations', () => {
    expect(settingsContents([item('plugins_list', 'plugins'), item('custom-panel', 'plugins')], 'plugins')).toHaveLength(2)
    expect(settingsContents([item('detect_faces', 'maintenance')], 'maintenance')[0]?.section).toBe('detect_faces')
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
