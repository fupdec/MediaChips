import {afterEach, describe, expect, it} from 'vitest'
import {createContextMenuStage, STAGE_OPEN_BODY_CLASS} from './contextMenuStage'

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
