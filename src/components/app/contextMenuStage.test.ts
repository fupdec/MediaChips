import {afterEach, describe, expect, it} from 'vitest'
import {createContextMenuStage, STAGE_OPEN_BODY_CLASS} from './contextMenuStage'
import type {StageLayout, StageRect} from './contextMenuStageLayout'

const origin: StageRect = {left: 0, top: 0, width: 200, height: 160}
const layout: StageLayout = {
  scale: 1,
  card: {left: 40, top: 40, width: 200, height: 160},
  cardSide: 'right',
  stageHeight: 160,
}

function box(width: number, height: number): DOMRect {
  return {left: 0, top: 0, right: width, bottom: height, width, height, x: 0, y: 0, toJSON() { return {} }}
}

function makeCard(previewHeight: number): HTMLElement {
  const card = document.createElement('div')
  card.className = 'item'
  card.innerHTML = `
    <div class="item_wrapper">
      <div class="item_preview"></div>
      <div class="item-playback-progress"></div>
      <div class="description">Title</div>
    </div>`
  card.getBoundingClientRect = () => box(origin.width, origin.height)
  const preview = card.querySelector('.item_preview') as HTMLElement
  preview.getBoundingClientRect = () => box(origin.width, previewHeight)
  document.body.append(card)
  return card
}

describe('context menu stage body class', () => {
  afterEach(() => {
    document.body.innerHTML = ''
    document.body.className = ''
  })

  it('marks <body> while the backdrop is up and clears it when the stage is torn down', () => {
    const stage = createContextMenuStage()
    stage.openBackdrop()
    expect(document.body.classList.contains(STAGE_OPEN_BODY_CLASS)).toBe(true)
    stage.close()
    expect(document.body.classList.contains(STAGE_OPEN_BODY_CLASS)).toBe(false)
    stage.finish()
    expect(document.querySelector('.context-menu-stage-backdrop')).toBeNull()
    expect(document.body.classList.contains(STAGE_OPEN_BODY_CLASS)).toBe(false)
  })
})

describe('context menu stage selection stack', () => {
  afterEach(() => {
    document.body.innerHTML = ''
    document.body.className = ''
  })

  it('shows other selected cards as pictures without the title band', () => {
    const top = makeCard(112)
    const other = makeCard(112)
    const stage = createContextMenuStage()
    stage.open(top, origin, layout, {others: [other], count: 2}, 48)

    const holder = document.querySelector('.context-menu-stage-card') as HTMLElement
    expect(holder.style.getPropertyValue('--stage-stack-height')).toBe('112px')

    const stackLayer = document.querySelector('.context-menu-stage-stack') as HTMLElement
    expect(stackLayer.style.getPropertyValue('--pile-rotate')).not.toBe('')
    expect(stackLayer.dataset.pileTransform).toContain('rotate(')

    const stacked = document.querySelector('.context-menu-stage-stack .item') as HTMLElement
    expect(stacked.querySelector('.description')).toBeNull()
    expect(stacked.querySelector('.item-playback-progress')).toBeNull()
    expect(stacked.querySelector('.item_preview')).not.toBeNull()
    expect(stacked.style.height).toBe('112px')

    const lifted = document.querySelector('.context-menu-stage-top') as HTMLElement
    expect(lifted.querySelector('.description')).not.toBeNull()
    expect(lifted.style.height).toBe('160px')

    stage.finish()
  })

  it('shows thumbnails for cards outside the grid and hides failed images', () => {
    const stage = createContextMenuStage()
    stage.open(makeCard(112), origin, layout, {others: ['/near.jpg', '/far.jpg'], count: 3})
    const images = Array.from(document.querySelectorAll('.context-menu-stage-stack > img'))
    expect(images.map(image => image.getAttribute('src'))).toEqual(['/far.jpg', '/near.jpg'])
    images[0].dispatchEvent(new Event('error'))
    expect(document.querySelector('.context-menu-stage-stack--blank img')).toBeNull()
    expect(document.querySelector('.context-menu-stage-stack > img')).toBe(images[1])
    stage.finish()
  })

  it('sizes a blank stack layer to the lifted card preview', () => {
    const top = makeCard(112)
    const stage = createContextMenuStage()
    stage.open(top, origin, layout, {others: [null], count: 2}, 48)

    const blank = document.querySelector('.context-menu-stage-stack--blank') as HTMLElement
    const holder = document.querySelector('.context-menu-stage-card') as HTMLElement
    expect(blank).not.toBeNull()
    expect(holder.style.getPropertyValue('--stage-stack-height')).toBe('112px')

    stage.finish()
  })
})
