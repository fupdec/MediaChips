import {describe, expect, it} from 'vitest'
import {buildMediaFacts, buildTagAssignmentFacts} from './itemFacts'

const t = (key: string) => key

describe('buildMediaFacts', () => {
  it('lists only the facts the media has, in a stable order', () => {
    const facts = buildMediaFacts({
      id: 1,
      width: 1920,
      height: 1080,
      duration: 148,
      filesize: 0,
      ext: 'mp4',
      codec: '',
      views: 3,
      createdAt: '2026-01-02T10:20:00',
    }, {t, includeViews: true})

    expect(facts.map((fact) => fact.key)).toEqual(['resolution', 'duration', 'ext', 'views', 'createdAt'])
    expect(facts[0].value).toBe('1920×1080')
    expect(facts.at(-1)?.value).toBe('2026-01-02 10:20')
  })

  it('falls back to the detected size and hides views when asked', () => {
    const facts = buildMediaFacts({id: 1, views: 5}, {t, fallbackWidth: 640, fallbackHeight: 480})
    expect(facts).toEqual([{key: 'resolution', label: 'settings_labels.appearance.resolution', value: '640×480'}])
  })
})

describe('buildTagAssignmentFacts', () => {
  it('is empty until the counts are known', () => {
    expect(buildTagAssignmentFacts(null, t)).toEqual([])
    expect(buildTagAssignmentFacts({media: 12, tags: 0}, t).map((fact) => fact.value)).toEqual(['12', '0'])
  })
})
