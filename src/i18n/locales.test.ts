import {describe, expect, it} from 'vitest'
import en from './en'
import ru from './ru'
import de from './de'
import es from './es'
import fr from './fr'
import ja from './ja'
import pt from './pt'
import cn from './cn'
import ko from './ko'
import pl from './pl'
import tr from './tr'
import itLocale from './it'
import tw from './tw'

type Messages = Record<string, unknown>

function flattenKeys(messages: Messages, prefix = '', keys: string[] = []): string[] {
  for (const [key, value] of Object.entries(messages)) {
    const path = prefix ? `${prefix}.${key}` : key
    if (value && typeof value === 'object' && !Array.isArray(value)) flattenKeys(value as Messages, path, keys)
    else keys.push(path)
  }
  return keys
}

function flattenStrings(messages: Messages, prefix = '', out: Record<string, string> = {}): Record<string, string> {
  for (const [key, value] of Object.entries(messages)) {
    const path = prefix ? `${prefix}.${key}` : key
    if (value && typeof value === 'object' && !Array.isArray(value)) flattenStrings(value as Messages, path, out)
    else if (typeof value === 'string') out[path] = value
  }
  return out
}

// Unique names: plural forms (`a | b | c`) legitimately repeat a placeholder a different number of times per language.
const placeholders = (text: string) => [...new Set(text.match(/\{[^}]+\}/g) ?? [])].sort()

const reference = new Set(flattenKeys(en))
const enStrings = flattenStrings(en)

// Every locale is fully translated: every key of en must exist.
const fullLocales: Record<string, Messages> = {ru, de, es, fr, ja, pt, cn, ko, pl, tr, it: itLocale, tw}

describe('i18n locales match en keys', () => {
  it.each(Object.keys(fullLocales))('%s has no missing or extra keys', (locale) => {
    const keys = new Set(flattenKeys(fullLocales[locale]))
    const missing = [...reference].filter(key => !keys.has(key))
    const extra = [...keys].filter(key => !reference.has(key))
    expect({missing, extra}).toEqual({missing: [], extra: []})
  })
})

describe('i18n locales keep the same {placeholders} as en', () => {
  it.each(Object.keys(fullLocales))('%s', (locale) => {
    const bad = Object.entries(flattenStrings(fullLocales[locale]))
      .filter(([key, text]) => key in enStrings && placeholders(text).join() !== placeholders(enStrings[key]).join())
      .map(([key]) => key)
    expect(bad).toEqual([])
  })
})

it.each(Object.entries({en, ...fullLocales}))('%s shows line breaks, not a literal "\\n"', (_locale, messages) => {
  const bad = Object.entries(flattenStrings(messages)).filter(([, text]) => text.includes('\\n')).map(([key]) => key)
  expect(bad).toEqual([])
})

it.each(Object.entries({en, ...fullLocales}))('%s refers to current settings categories in messages', (_locale, messages) => {
  const strings = flattenStrings(messages)
  const destinations: Record<string, string> = {
    'remote_errors.auth_required': 'connections',
    'remote_errors.unknown': 'connections',
    'originals.drive_authorization': 'connections',
    'originals.errors.drive_write_authorization': 'connections',
    'globalSearch.semanticEmptyIndex': 'maintenance',
    'globalSearch.health_hint_index': 'maintenance',
    'video_upscale.custom_model_empty': 'processing',
    'onboarding.steps.done.body': 'connections',
    'library_profile_suggest.later_toast_text': 'library',
    'empty_states.watch_folder_failed_text': 'connections',
    'settings_labels.local_ai.not_ready': 'processing',
    'settings_labels.local_ai.not_ready_enable': 'processing',
    'settings_labels.general.lan_without_password_warning': 'general',
    'settings_labels.general.lan_password_required': 'general',
    'settings_labels.field_pinning.no_tag_categories': 'library',
    'media.adding.make_library_smart_blind_faces_need_category': 'maintenance',
    'player.video_format_not_supported': 'viewing',
    'player.audio_format_not_supported': 'viewing',
    'auto_connect.library_blocked_subtitle': 'database',
    'home.available_under_tools': 'library',
  }
  const bad = Object.entries(destinations).filter(([key, tab]) => {
    // Some messages are still entirely in English in other locales.
    const labels = key === 'settings_labels.general.lan_password_required' && strings[key] === enStrings[key]
      ? enStrings
      : strings
    return !strings[key]?.includes(`${labels['common.settings']} → ${labels[`settingsLayout.${tab}`]}`)
  }).map(([key]) => key)
  expect(bad).toEqual([])
})
