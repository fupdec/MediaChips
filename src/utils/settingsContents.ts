import type {SettingsSearchItem} from './settingsNavigation'

const MAINTENANCE_GROUPS = [
  {titleKey: 'maintenanceView.overview', sections: ['library_health_guide']},
  {titleKey: 'maintenanceView.missing', sections: ['find_missing', 'bulk_paths']},
  {titleKey: 'maintenanceView.duplicates', sections: ['find_duplicates', 'copy_discovery', 'visual_hash_backfill', 'fingerprint_backfill', 'duplicate_options']},
  {titleKey: 'maintenanceView.tools', sections: [
    'generate_video_images', 'generate_video_grids', 'generate_image_thumbs', 'tag_image_ai_upscale',
    'video_codec_backfill', 'media_created_backfill', 'clip_embedding_backfill',
  ]},
  {titleKey: 'maintenanceView.faces', sections: ['detect_faces']},
  {titleKey: 'settingsLayout.maintenance_cleanup', sections: ['clear_generated', 'library_reset']},
]

// Follow the visual order of the sections, excluding legacy search aliases and dialog actions.
const SECTION_ORDER: Record<string, string[]> = {
  general: ['locale', 'behavior', 'filtering', 'network', 'login', 'appearance_sfw'],
  appearance: ['appearance_theme', 'appearance_colors', 'appearance_navigation', 'appearance_cards', 'appearance_page'],
  viewing: ['video_player', 'video_preview', 'appearance_image_viewer'],
  library: ['field_pinning', 'tag_categories', 'meta', 'media_types', 'chip_recipes', 'quick_tags', 'parse_library_tags', 'folder_tags'],
  connections: ['watched_folders', 'sources', 'metadata_transfer'],
  processing: ['automatic_image_tags', 'generate_auto_chapters', 'local_ai', 'upscale_models', 'marker_moments'],
  maintenance: MAINTENANCE_GROUPS.flatMap(group => group.sections),
  database: ['databases', 'open_data_folder', 'change_history'],
  about: ['registration', 'about', 'server_logs'],
}

export function settingsContents(items: SettingsSearchItem[], tab: string, demo = false): Array<SettingsSearchItem & {groupTitleKey?: string}> {
  const sections = items.filter(item => item.tab === tab)
  const order = demo && tab === 'general' ? ['locale'] : SECTION_ORDER[tab]
  if (!order) return sections
  return order.flatMap(key => sections.filter(item => item.section === key)).map(item => {
    if (tab !== 'maintenance') return item
    const group = MAINTENANCE_GROUPS.find(group => group.sections.includes(item.section))
    return {...item, groupTitleKey: group?.titleKey}
  })
}

/** Use the last heading above the reading line; short final sections still activate at the bottom. */
export function currentSettingsSection(entries: Array<{section: string; top: number}>, atBottom = false): string {
  const ordered = [...entries].sort((a, b) => a.top - b.top)
  if (atBottom) return ordered.at(-1)?.section || ''
  return ordered.filter(entry => entry.top <= 24).at(-1)?.section || ordered[0]?.section || ''
}
