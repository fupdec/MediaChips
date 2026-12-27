import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {expect, it} from 'vitest'
import {createApp, h} from 'vue'
import SettingsHealthProgress from './SettingsHealthProgress.vue'

it.each([
  {percent: 0, active: false, expected: '0'},
  {percent: 42.7, active: false, expected: '42'},
  {percent: 65, active: true, expected: '65'},
  {percent: 100, active: false, expected: '100'},
])('shows a progress bar for $percent% (active: $active)', ({percent, active, expected}) => {
  const root = document.createElement('div')
  root.className = 'settings-page--styled-sections settings-page--maintenance'
  root.innerHTML = '<div class="settings-maintenance"><div class="maintenance-row"></div></div>'
  document.body.appendChild(root)

  const style = document.createElement('style')
  style.textContent = readFileSync(resolve(process.cwd(), 'src/components/settings/settingsCards.css'), 'utf8')
  document.head.appendChild(style)

  const app = createApp({render: () => h(SettingsHealthProgress, {label: 'Processed', percent, active})})
  try {
    app.mount(root.querySelector('.maintenance-row')!)
    const bar = root.querySelector<HTMLElement>('[role="progressbar"]')
    expect(bar).not.toBeNull()
    expect(getComputedStyle(bar!).display).not.toBe('none')
    expect(bar!.getAttribute('aria-valuenow')).toBe(expected)
    expect(bar!.querySelector<HTMLElement>('.health-progress__fill')!.style.width).toBe(`${percent}%`)
    expect(root.querySelector('.health-progress__pct')!.textContent!.trim()).toBe(`${expected}%`)
  } finally {
    app.unmount()
    root.remove()
    style.remove()
  }
})