import {describe, expect, it} from 'vitest'
import {
  buildReviewAssignedChipVisual,
  buildReviewDockTagVisual,
} from './reviewModeTagVisual'

describe('buildReviewAssignedChipVisual', () => {
  it('uses the tag color when the category enables colors', () => {
    const visual = buildReviewAssignedChipVisual({
      metaColorEnabled: true,
      tagColor: '#e91e63',
      chipVariant: 'flat',
    })
    expect(visual.color).toBe('#e91e63')
    expect(visual.variant).toBe('flat')
    expect(visual.className).toContain('tag-chip--colored')
  })

  it('falls back to tonal without a real color', () => {
    const visual = buildReviewAssignedChipVisual({
      metaColorEnabled: true,
      tagColor: '#777',
    })
    expect(visual.color).toBeUndefined()
    expect(visual.variant).toBe('tonal')
  })

  it('mutes chip colors like cards when requested', () => {
    const visual = buildReviewAssignedChipVisual({
      metaColorEnabled: true,
      tagColor: '#e91e63',
      chipVariant: 'flat',
    }, {muted: true})
    expect(visual.color).toBeUndefined()
    expect(visual.variant).toBe('flat')
    expect(visual.style).toEqual({'--card-tag-accent': '#e91e63'})
    expect(visual.className).toContain('tag-chip--muted')
    expect(visual.className).toContain('tag-chip--colored')
    expect(visual.className).not.toContain('tag-chip--light')
  })
})

describe('buildReviewDockTagVisual', () => {
  it('uses only a colored border when the tag has a color', () => {
    const visual = buildReviewDockTagVisual({
      metaColorEnabled: true,
      tagColor: '#2196f3',
    }, {assigned: true})
    expect(visual.colored).toBe(true)
    expect(visual.style).toEqual({borderColor: '#2196f3'})
    expect(visual.style.background).toBeUndefined()
    expect(visual.className).toContain('review-mode__tag--colored')
    expect(visual.className).toContain('review-mode__tag--on')
  })

  it('omits border color when colors are disabled', () => {
    const visual = buildReviewDockTagVisual({
      metaColorEnabled: false,
      tagColor: '#2196f3',
    })
    expect(visual.colored).toBe(false)
    expect(visual.style.borderColor).toBeUndefined()
  })
})
