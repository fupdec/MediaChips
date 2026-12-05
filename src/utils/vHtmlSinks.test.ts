// @vitest-environment node
import fs from 'fs'
import path from 'path'
import {describe, expect, it} from 'vitest'

/**
 * Every `v-html` renders raw markup in a window that has a preload bridge, so
 * library text (tag names, synonyms, file names, imported metadata) must never
 * reach one unescaped. A new sink has to go through sanitizeInlineHtml / t(),
 * or be listed below with the reason it is safe.
 */

const SRC = path.resolve(__dirname, '..')

/** `file|expression` -> why the markup is trusted or already escaped. */
const REVIEWED_SINKS: Record<string, string> = {
  'components/app/appbar/GlobalSearch.vue|getNameHighlighted(row.item.name ?? \'\')': 'highlightGlobalSearchText sanitizes',
  'components/app/appbar/GlobalSearch.vue|getNameHighlighted(getMatchedSynonymsText(row.item as GlobalSearchTag))': 'highlightGlobalSearchText sanitizes',
  'components/app/appbar/GlobalSearch.vue|getNameHighlighted(getMatchedBookmarkText(row.item))': 'highlightGlobalSearchText sanitizes',
  'components/app/appbar/GlobalSearch.vue|getNameHighlighted(getMatchedContentText(row.item))': 'highlightGlobalSearchText sanitizes',
  'components/app/appbar/GlobalSearch.vue|getNameHighlighted(getMatchedTagChipLabel(rowMatchedTags(row)[0]))': 'highlightGlobalSearchText sanitizes',
  'components/app/player/PlayerSubtitles.vue|subtitleHtml': 'cueTextToHtml escapes cue text and keeps only b/i/u',
  'components/regex/RegexBuilder.vue|highlightHtml': 'built from escapeHtml pieces',
  'components/dialogs/filters/FiltersAdd.vue|highlight(getFilterText(item))': 'highlightChars sanitizes',
  'components/dialogs/filters/FiltersAdd.vue|highlight(getFilterText(getFilterParam(item.raw)))': 'highlightChars sanitizes',
  'components/dialogs/DialogChangelog.vue|selected.content': 'bundled CHANGELOG.md / release notes of the app itself',
  'components/dialogs/DialogVersionHistory.vue|selected.content': 'bundled CHANGELOG.md and version history',
  'components/dialogs/DialogDocumentation.vue|selected.content': 'bundled documentation',
  'components/app/player/PlayerTransportPlayback.vue|player.paused ? t(\'player.controls.play\') : t(\'player.controls.pause\')': 'i18n strings only',
  'components/app/player/PlayerTransportView.vue|player.fullscreen ? t(\'player.controls.exit_fullscreen\') : t(\'player.controls.fullscreen\')': 'i18n strings only',
}

const SAFE_PREFIXES = ['sanitizeInlineHtml(', 't(']

function listVueFiles(dir: string): string[] {
  return fs.readdirSync(dir, {withFileTypes: true}).flatMap((entry) => {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) return listVueFiles(full)
    return entry.name.endsWith('.vue') ? [full] : []
  })
}

function collectSinks(): Array<{key: string; file: string; expression: string}> {
  return listVueFiles(SRC).flatMap((file) => {
    const source = fs.readFileSync(file, 'utf8')
    const rel = path.relative(SRC, file).split(path.sep).join('/')
    return [...source.matchAll(/v-html="([^"]*)"/g)].map((match) => {
      const expression = match[1].trim()
      return {key: `${rel}|${expression}`, file: rel, expression}
    })
  })
}

describe('v-html sinks', () => {
  const sinks = collectSinks()

  it('finds the sinks it is meant to guard', () => {
    expect(sinks.length).toBeGreaterThan(10)
  })

  it('escape library text or are reviewed as trusted', () => {
    const unsafe = sinks
      .filter(({key, expression}) => !SAFE_PREFIXES.some((prefix) => expression.startsWith(prefix)) && !(key in REVIEWED_SINKS))
      .map(({key}) => key)
    expect(unsafe).toEqual([])
  })

  it('keeps the reviewed list free of stale entries', () => {
    const present = new Set(sinks.map(({key}) => key))
    expect(Object.keys(REVIEWED_SINKS).filter((key) => !present.has(key))).toEqual([])
  })
})
