import {describe, expect, it} from 'vitest'
import {resolveDragRegion} from '@/services/tauriShell'

function build(html: string): HTMLElement {
  const root = document.createElement('div')
  root.innerHTML = html
  document.body.appendChild(root)
  return root
}

const readRegion = (el: Element) => el.getAttribute('data-region') ?? ''

describe('resolveDragRegion', () => {
  it('drags from a caption area and its plain children', () => {
    const root = build('<header data-region="drag"><span id="t">Title</span></header>')
    expect(resolveDragRegion(root.querySelector('#t'), readRegion)).toBe(true)
    expect(resolveDragRegion(root.querySelector('header'), readRegion)).toBe(true)
  })

  it('never drags from buttons, links, inputs or no-drag areas', () => {
    const root = build(`
      <header data-region="drag">
        <button id="b"><i id="icon"></i></button>
        <a id="a" href="#">x</a>
        <input id="i">
        <div data-region="no-drag"><span id="nd">x</span></div>
      </header>`)
    for (const id of ['b', 'icon', 'a', 'i', 'nd']) {
      expect(resolveDragRegion(root.querySelector(`#${id}`), readRegion)).toBe(false)
    }
  })

  it('ignores content outside any drag region', () => {
    const root = build('<main><p id="p">x</p></main>')
    expect(resolveDragRegion(root.querySelector('#p'), readRegion)).toBe(false)
    expect(resolveDragRegion(null, readRegion)).toBe(false)
  })
})
