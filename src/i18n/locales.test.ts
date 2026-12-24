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
