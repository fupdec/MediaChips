import {describe, expect, it} from 'vitest'
import {computeContextMenuStageLayout} from './contextMenuStageLayout'

const viewport = {width: 1600, height: 900}
const menu = {width: 240, height: 400}

describe('computeContextMenuStageLayout', () => {
  it('opens the menu at the cursor and puts the card on the roomier side', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 300, width: 200, height: 180},
      menu,
      viewport,
      cursor: {x: 250, y: 350},
    })!
    expect(layout.scale).toBeCloseTo(1.9)
    expect(layout.menu).toEqual({left: 250, top: 350})
    expect(layout.cardSide).toBe('right')
    expect(layout.card.left).toBe(250 + menu.width + 16)
    expect(layout.card.top).toBe(layout.menu.top)
  })

  it('keeps the menu next to the cursor for a card at the right edge', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 1380, top: 300, width: 200, height: 180},
      menu,
      viewport,
      cursor: {x: 1500, y: 400},
    })!
    // No room right of the cursor: the menu flips left of it, like the plain menu.
    expect(layout.menu.left).toBe(1500 - menu.width)
    expect(layout.cardSide).toBe('left')
    expect(layout.card.left + layout.card.width).toBe(layout.menu.left - 16)
  })

  it('keeps the card against the menu for a wide target far from the click', () => {
    // A widget row spanning the page: its centre is far right of the cursor.
    const layout = computeContextMenuStageLayout({
      card: {left: 900, top: 100, width: 380, height: 500},
      menu,
      viewport,
      cursor: {x: 150, y: 300},
      maxScale: 1,
    })!
    expect(layout.cardSide).toBe('right')
    expect(layout.card.left).toBe(150 + menu.width + 16)
  })

  it('moves the menu only as far as the card needs when neither side fits', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 0, top: 300, width: 400, height: 200},
      menu,
      viewport: {width: 1000, height: 900},
      cursor: {x: 400, y: 400},
      maxScale: 1,
    })!
    expect(layout.cardSide).toBe('left')
    expect(layout.card.left).toBe(16)
    expect(layout.menu.left).toBe(16 + 400 + 16)
  })

  it('flips the menu up near the bottom and keeps everything on screen', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 0, top: 820, width: 200, height: 180},
      menu,
      viewport,
      cursor: {x: 100, y: 880},
    })!
    expect(layout.menu.top).toBe(880 - menu.height)
    expect(layout.card.left).toBeGreaterThanOrEqual(16)
    expect(layout.card.top + layout.card.height).toBeLessThanOrEqual(viewport.height - 16)
  })

  it('caps the scale and never shrinks a large card', () => {
    const tiny = computeContextMenuStageLayout({card: {left: 0, top: 0, width: 100, height: 80}, menu, viewport})!
    expect(tiny.scale).toBe(2)
    const large = computeContextMenuStageLayout({card: {left: 0, top: 0, width: 500, height: 400}, menu, viewport})!
    expect(large.scale).toBe(1)
  })

  it('with fitToTarget shrinks a large card to the target width', () => {
    const large = computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 500, height: 400},
      menu,
      viewport,
      fitToTarget: true,
    })!
    expect(large.card.width).toBeCloseTo(380)
  })

  it('falls back when there is no room for the card next to the menu', () => {
    expect(computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 1400, height: 60},
      menu,
      viewport,
    })).toBeNull()
    expect(computeContextMenuStageLayout({
      card: {left: 0, top: 0, width: 200, height: 180},
      menu: {width: 240, height: 1000},
      viewport,
    })).toBeNull()
  })

  it('places a taller stage (card plus detail body) inside the viewport', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 600, width: 200, height: 180},
      menu,
      viewport,
      stageHeight: 700,
    })!
    expect(layout.stageHeight).toBe(700)
    expect(layout.card.top + 700).toBeLessThanOrEqual(viewport.height - 16)
    // Lifted above the menu top only as far as it has to.
    expect(layout.card.top).toBe(viewport.height - 16 - 700)
  })

  it('caps a stage taller than the viewport', () => {
    const layout = computeContextMenuStageLayout({
      card: {left: 100, top: 300, width: 200, height: 180},
      menu,
      viewport,
      stageHeight: 5000,
    })!
    expect(layout.stageHeight).toBe(viewport.height - 32)
    expect(layout.card.top).toBe(16)
  })
  it('stops growing a card once its tall picture reaches maxPreviewHeight', () => {
    const tall = {left: 100, top: 100, width: 180, height: 360}
    const free = computeContextMenuStageLayout({card: tall, menu, viewport: {width: 1920, height: 2000}})!
    expect(free.scale).toBe(2)
    const capped = computeContextMenuStageLayout({
      card: tall,
      menu,
      viewport: {width: 1920, height: 2000},
      previewHeight: 300,
      maxPreviewHeight: 360,
      fitToTarget: true,
    })!
    expect(capped.scale).toBeCloseTo(1.2)
    // The same tall card from a bigger grid size ends up just as big on stage.
    const big = computeContextMenuStageLayout({
      card: {left: 100, top: 100, width: 360, height: 720},
      menu,
      viewport: {width: 1920, height: 2000},
      previewHeight: 600,
      maxPreviewHeight: 360,
      fitToTarget: true,
    })!
    expect(big.card.width).toBeCloseTo(capped.card.width)
    expect(big.card.height).toBeCloseTo(capped.card.height)
  })
})
