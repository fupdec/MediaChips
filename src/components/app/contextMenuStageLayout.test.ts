import {describe, expect, it} from 'vitest'
import {
  computeContextMenuStageLayout,
  contextMenuStageBands,
  placeContextMenu,
  type StageRect,
} from './contextMenuStageLayout'

const viewport = {width: 1600, height: 900}
const menuSize = {width: 240, height: 400}
const menuAt = (left: number, top: number): StageRect => ({left, top, ...menuSize})

describe('placeContextMenu', () => {
  it('opens right of and below the cursor', () => {
    expect(placeContextMenu({x: 300, y: 200}, menuSize, viewport)).toEqual({left: 300, top: 200})
  })

  it('flips to the other side of the cursor near the right and bottom edges', () => {
    expect(placeContextMenu({x: 1500, y: 800}, menuSize, viewport)).toEqual({left: 1260, top: 400})
  })

  it('stays inside the window when it fits neither side', () => {
    const pos = placeContextMenu({x: 100, y: 100}, {width: 240, height: 880}, viewport)
    expect(pos.top).toBe(8)
  })
})

describe('contextMenuStageBands', () => {
  it('measures the free room left and right of the menu', () => {
    expect(contextMenuStageBands(menuAt(400, 0), viewport)).toEqual({left: 368, right: 928})
    expect(contextMenuStageBands(menuAt(10, 0), viewport).left).toBe(0)
  })
})

describe('computeContextMenuStageLayout', () => {
  it('puts the card right against the menu in the roomier band', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 300, width: 200, height: 180},
      menu: menuAt(250, 350),
      viewport,
    })!
    expect(layout.scale).toBeCloseTo(1.9)
    expect(layout.cardSide).toBe('right')
    expect(layout.card.left).toBe(250 + menuSize.width + 16)
    expect(layout.card.top).toBe(350)
  })

  it('uses the band over the sidebar for a card at the right edge', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 1380, top: 300, width: 200, height: 180},
      menu: menuAt(1260, 400),
      viewport,
    })!
    expect(layout.cardSide).toBe('left')
    expect(layout.card.left + layout.card.width).toBeCloseTo(1260 - 16)
  })

  it('never covers the menu', () => {
    for (const x of [16, 200, 500, 800, 1100, 1344]) {
      const menu = menuAt(x, 100)
      const layout = computeContextMenuStageLayout({
        card: {left: 600, top: 300, width: 240, height: 300},
        menu,
        viewport,
        fitToTarget: true,
      })
      if (!layout) continue
      const cardRight = layout.card.left + layout.card.width
      expect(cardRight <= menu.left - 16 + 1e-6 || layout.card.left >= menu.left + menu.width + 16 - 1e-6).toBe(true)
      expect(layout.card.left).toBeGreaterThanOrEqual(16)
      expect(cardRight).toBeLessThanOrEqual(viewport.width - 16 + 1e-6)
    }
  })

  it('keeps the side the card is on when both bands fit it at full size', () => {
    const menu = menuAt(700, 100)
    const fromLeft = computeContextMenuStageLayout({card: {left: 100, top: 0, width: 200, height: 180}, menu, viewport})!
    const fromRight = computeContextMenuStageLayout({card: {left: 1200, top: 0, width: 200, height: 180}, menu, viewport})!
    expect(fromLeft.cardSide).toBe('left')
    expect(fromRight.cardSide).toBe('right')
  })

  it('prefers the band that shows the card bigger', () => {
    // Card sits left of the menu, but only the right band fits it at the aimed size.
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 0, width: 200, height: 180},
      menu: menuAt(330, 100),
      viewport,
    })!
    expect(layout.cardSide).toBe('right')
    expect(layout.scale).toBeCloseTo(1.9)
  })

  it('shrinks the card into a narrow band, but gives up once it would be too small', () => {
    const narrow = {width: 1000, height: 900}
    // Both bands are 348px wide: a 400px card fits at 87%.
    const fits = computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 400, height: 200},
      menu: menuAt(380, 100),
      viewport: narrow,
      maxScale: 1,
    })!
    expect(fits.card.width).toBeCloseTo(348)
    // A 500px card would drop below 75% of its size.
    expect(computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 500, height: 200},
      menu: menuAt(380, 100),
      viewport: narrow,
      maxScale: 1,
    })).toBeNull()
  })

  it('caps the scale and never shrinks a large card without fitToTarget', () => {
    const tiny = computeContextMenuStageLayout({card: {left: 0, top: 0, width: 100, height: 80}, menu: menuAt(700, 0), viewport})!
    expect(tiny.scale).toBe(2)
    const large = computeContextMenuStageLayout({card: {left: 0, top: 0, width: 500, height: 400}, menu: menuAt(700, 0), viewport})!
    expect(large.scale).toBe(1)
  })

  it('with fitToTarget shrinks a large card to the target width', () => {
    const large = computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 500, height: 400},
      menu: menuAt(700, 0),
      viewport,
      fitToTarget: true,
    })!
    expect(large.card.width).toBeCloseTo(380)
  })

  it('aligns the card top with the menu and lifts a tall stage just enough', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 600, width: 200, height: 180},
      menu: menuAt(700, 300),
      viewport,
      stageHeight: 700,
    })!
    expect(layout.stageHeight).toBe(700)
    expect(layout.card.top).toBe(viewport.height - 16 - 700)
  })

  it('caps a stage taller than the viewport', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 300, width: 200, height: 180},
      menu: menuAt(700, 300),
      viewport,
      stageHeight: 5000,
    })!
    expect(layout.stageHeight).toBe(viewport.height - 32)
    expect(layout.card.top).toBe(16)
  })

  it('stops growing a card once its tall picture reaches maxPreviewHeight', () => {
    const tall = {left: 100, top: 100, width: 180, height: 360}
    const big = {width: 1920, height: 2000}
    const menu = menuAt(900, 100)
    const free = computeContextMenuStageLayout({card: tall, menu, viewport: big})!
    expect(free.scale).toBe(2)
    const capped = computeContextMenuStageLayout({
      card: tall,
      menu,
      viewport: big,
      previewHeight: 300,
      maxPreviewHeight: 360,
      fitToTarget: true,
    })!
    expect(capped.scale).toBeCloseTo(1.2)
    // The same tall card from a bigger grid size ends up just as big on stage.
    const larger = computeContextMenuStageLayout({
      card: {left: 100, top: 100, width: 360, height: 720},
      menu,
      viewport: big,
      previewHeight: 600,
      maxPreviewHeight: 360,
      fitToTarget: true,
    })!
    expect(larger.card.width).toBeCloseTo(capped.card.width)
    expect(larger.card.height).toBeCloseTo(capped.card.height)
  })
})
