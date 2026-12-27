import type {SettingsSearchItem} from './settingsNavigation'

// Follow the visual order of the sections, excluding legacy search aliases and dialog actions.
const SECTION_ORDER: Record<string, string[]> = {
  general: ['locale', 'behavior', 'filtering', 'network', 'login', 'appearance_sfw'],
  appearance: ['appearance_theme', 'appearance_colors', 'appearance_navigation', 'appearance_cards', 'appearance_page'],
  viewing: ['video_player', 'video_preview', 'appearance_image_viewer'],
  library: ['field_pinning', 'tag_categories', 'meta', 'media_types', 'chip_recipes', 'quick_tags', 'parse_library_tags', 'folder_tags'],
  connections: ['watched_folders', 'sources', 'metadata_transfer'],
  processing: ['automatic_image_tags', 'generate_auto_chapters', 'local_ai', 'upscale_models', 'marker_moments'],
  copies: ['file_availability', 'find_missing', 'change_root', 'bulk_paths', 'detach_copies', 'copy_discovery', 'source_mapping', 'find_duplicates', 'duplicate_options', 'duplicate_merge', 'duplicate_verification', 'duplicate_automation', 'file_fingerprints'],
  maintenance: [
    'library_health_guide',
    'video_codec_backfill',
    'media_created_backfill',
    'fingerprint_backfill', 'visual_hash_backfill',
    'clip_embedding_backfill',
    'detect_faces',
    'generate_video_images', 'generate_video_grids', 'generate_image_thumbs',
    'tag_image_ai_upscale',
    'clear_generated',
    'library_reset',
  ],
  database: ['databases', 'open_data_folder', 'change_history'],
  about: ['registration', 'about', 'server_logs'],
}

const MAINTENANCE_GROUPS: Record<string, string> = {
  video_codec_backfill: 'settingsLayout.maintenance_data_analysis',
  media_created_backfill: 'settingsLayout.maintenance_data_analysis',
  fingerprint_backfill: 'settingsLayout.maintenance_data_analysis',
  visual_hash_backfill: 'settingsLayout.maintenance_data_analysis',
  clip_embedding_backfill: 'settingsLayout.maintenance_data_analysis',
  detect_faces: 'settingsLayout.maintenance_data_analysis',
  generate_video_images: 'settingsLayout.maintenance_images',
  generate_video_grids: 'settingsLayout.maintenance_images',
  generate_image_thumbs: 'settingsLayout.maintenance_images',
  tag_image_ai_upscale: 'settingsLayout.maintenance_images',
  clear_generated: 'settingsLayout.maintenance_cleanup',
  library_reset: 'settingsLayout.maintenance_cleanup',
}

const COPIES_GROUPS: Record<string, string> = {
  find_missing: 'settingsLayout.copies_paths_group',
  change_root: 'settingsLayout.copies_paths_group',
  bulk_paths: 'settingsLayout.copies_paths_group',
  detach_copies: 'settingsLayout.copies_paths_group',
  duplicate_options: 'duplicateSimilarity.levelsTitle',
  duplicate_merge: 'duplicateSimilarity.afterMerge',
  duplicate_verification: 'duplicateSimilarity.reliabilityTitle',
  duplicate_automation: 'duplicateSimilarity.reliabilityTitle',
  file_fingerprints: 'duplicateSimilarity.reliabilityTitle',
}

export function settingsContents(items: SettingsSearchItem[], tab: string, demo = false): Array<SettingsSearchItem & {groupTitleKey?: string}> {
  const sections = items.filter(item => item.tab === tab)
  const order = demo && tab === 'general' ? ['locale'] : SECTION_ORDER[tab]
  if (!order) return sections
  return order.flatMap(key => sections.filter(item => item.section === key).map(item => {
    if (tab === 'maintenance') {
      const groupTitleKey = MAINTENANCE_GROUPS[key]
      return groupTitleKey ? {...item, groupTitleKey} : item
    }
    if (tab !== 'copies' || key === 'file_availability') return item
    return {...item, groupTitleKey: COPIES_GROUPS[key] || 'settingsLayout.copies_duplicates_group'}
  }))
}

/** Use the last heading above the reading line; short final sections still activate at the bottom. */
export function currentSettingsSection(entries: Array<{section: string; top: number}>, atBottom = false): string {
  const ordered = [...entries].sort((a, b) => a.top - b.top)
  if (atBottom) return ordered.at(-1)?.section || ''
  return ordered.filter(entry => entry.top <= 24).at(-1)?.section || ordered[0]?.section || ''
}
