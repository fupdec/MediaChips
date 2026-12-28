import {expect, it} from 'vitest'
import {createApp} from 'vue'
import CompactPath from './CompactPath.vue'

it('shows the same readable remote path in the tooltip and the split label', () => {
  const host = document.createElement('div')
  const app = createApp(CompactPath, {path: 'nas://server/My%20Files/%23test%2520.mp4'})
  app.mount(host)
  try {
    expect(host.querySelector('.compact-path__folder')?.textContent).toBe('nas://server/My Files/')
    expect(host.querySelector('.compact-path__name')?.textContent).toBe('#test%20.mp4')
    expect(host.querySelector('.compact-path')?.getAttribute('title')).toBe(host.textContent)
  } finally {
    app.unmount()
  }
})
