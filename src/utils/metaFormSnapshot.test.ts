import {expect, it} from 'vitest'
import {metaFormSnapshot} from './metaFormSnapshot'

const defaults = {name: '', hidden: false, parser: true, pathRegex: '', pathRegexReplace: '$1', pathRegexEnabled: false, imageAspectRatio: 1}

it('ignores defaults that the settings panels fill in after mounting', () => {
  const stored = {name: 'Actors', hidden: 0, parser: null, pathRegex: '(.+)', pathRegexReplace: '', pathRegexEnabled: null}
  const normalized = {
    name: 'Actors', hidden: false, parser: true, pathRegex: '(.+)', pathRegexReplace: '$1', pathRegexEnabled: true,
    imageAspectRatio: 1, categoryKind: 'generic', birthDateMetaId: null,
  }
  expect(metaFormSnapshot(stored, defaults)).toEqual(metaFormSnapshot(normalized, defaults))
})

it('sees real edits', () => {
  const before = metaFormSnapshot({name: 'Actors', birthDateMetaId: null}, defaults)
  expect(metaFormSnapshot({name: 'Actors', birthDateMetaId: 4}, defaults)).not.toEqual(before)
  expect(metaFormSnapshot({name: 'Actors', hidden: true}, defaults)).not.toEqual(before)
})
