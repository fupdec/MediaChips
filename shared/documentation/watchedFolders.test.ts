import {expect, it} from 'vitest'
import {documentationTranslations, localizeDocumentation} from './translations'

it.each(Object.keys(documentationTranslations))('explains watched folders and folder browsing in %s', (locale) => {
  const [article] = localizeDocumentation([{id: 'sets.tools.watched_folders'}], locale)
  const content = String(article.content)
  expect(content).toMatch(/<h3>[^<]+<\/h3>/)
  expect(content).toContain('<code>/media</code>')
  expect(content).toContain('<code>MEDIA_CHIPS_MEDIA_ROOTS</code>')
  expect(content).not.toContain('{places}')
  expect(content).not.toContain('Topaz Video')
})
