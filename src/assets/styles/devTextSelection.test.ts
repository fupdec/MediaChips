import {readFileSync} from 'node:fs'
import path from 'node:path'
import {describe, expect, it} from 'vitest'

describe('dev text selection', () => {
  it('stays off on grid cards, where a second click would highlight a whole column', () => {
    const scss = readFileSync(path.join(__dirname, 'app.scss'), 'utf8')
    const rules = scss.match(/^html\.dev-text-selection[^{]*\{[^}]*\}/gm) ?? []
    const style = document.createElement('style')
    style.textContent = rules.join('\n')
    document.head.append(style)
    document.documentElement.classList.add('dev-text-selection')
    document.body.innerHTML = `
      <p id="text">text</p>
      <div class="item" data-item-id="1"><span id="title">title</span></div>
    `
    const userSelect = (id: string) =>
      getComputedStyle(document.getElementById(id)!).getPropertyValue('user-select')

    expect(userSelect('text')).toBe('text')
    expect(userSelect('title')).toBe('none')

    style.remove()
    document.documentElement.classList.remove('dev-text-selection')
    document.body.innerHTML = ''
  })
})
