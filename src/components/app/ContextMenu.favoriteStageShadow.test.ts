import {readFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'

/**
 * Favorite pink glow on `.item.favorite > .item_wrapper` outranks a plain
 * `.context-menu-stage-card > .item .item_wrapper { box-shadow: none }` rule.
 * The stage must clear that glow (and the image-only thumbnail glow) so only
 * `.context-menu-stage-shadow` paints around the lifted card.
 */
describe('context menu stage favorite shadow', () => {
  const source = readFileSync(
    join(dirname(fileURLToPath(import.meta.url)), 'ContextMenu.vue'),
    'utf8',
  )

  it('clears favorite glow on the lifted card and its image-only preview', () => {
    expect(source).toContain('.context-menu-stage-card > .item.favorite .item_wrapper')
    expect(source).toContain('.context-menu-stage-card > .item.favorite .item_preview')
    expect(source).toMatch(
      /\.context-menu-stage-card > \.item\.favorite \.item_wrapper[\s\S]*?box-shadow:\s*none !important/,
    )
  })
})
