import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import {describe, expect, it} from 'vitest'

const layoutsRoot = join(__dirname)
const itemsRoot = join(__dirname, '..', 'components', 'items')

describe('regular retained path eager-preview', () => {
  it('wires eager-preview onto both RetainedItem → Item media slots', () => {
    const source = readFileSync(join(layoutsRoot, 'LayoutItems.vue'), 'utf8')
    const wires = source.match(/:eager-preview="retainDistantCards"/g) || []
    // Grouped and flat regular grids both mount RetainedItem → Item.
    expect(wires).toHaveLength(2)
  })

  it('makes showPreview true from eagerPreview without waiting on a second IntersectionObserver', () => {
    const source = readFileSync(join(itemsRoot, 'Item.vue'), 'utf8')
    expect(source).toContain('const showPreview = computed(() => props.eagerPreview || isInView.value)')
    expect(source).toMatch(
      /Outer window already decided the card is nearby \(virtual grid \/ RetainedItem\)/,
    )
  })
})
