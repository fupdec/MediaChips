import {afterEach, describe, expect, it} from 'vitest'
import {createApp} from 'vue'
import {createI18n} from 'vue-i18n'
import HistoryValue from './HistoryValue.vue'

let app: ReturnType<typeof createApp> | undefined
afterEach(() => app?.unmount())

function render(value: unknown, field?: string) {
  const host = document.createElement('div')
  app = createApp(HistoryValue, {value, field})
  app.use(createI18n({legacy: false, locale: 'en', messages: {en: {change_history: {
    no_value: 'No value', empty_value: 'Empty string', present: 'Assigned', absent: 'Not assigned', fields: {text: 'Text'},
  }}}}))
  app.mount(host)
  return host
}

describe('HistoryValue', () => {
  it.each([[null, 'No value'], ['', 'Empty string'], [0, '0'], [false, 'Not assigned'], [true, 'Assigned']])('preserves the meaning of %s', (value, expected) => {
    expect(render(value).textContent).toBe(expected)
  })

  it('renders a date as readable text while retaining the original timestamp', () => {
    const value = '2026-09-24T23:14:23.187Z'
    const host = render(value, 'mediaCreatedAt')
    expect(host.querySelector('time')?.getAttribute('datetime')).toBe(value)
    expect(host.querySelector('time')?.getAttribute('title')).toBe(value)
    expect(host.textContent).toContain('2026')
    expect(host.textContent).not.toContain('T23:14')
  })

  it('unwraps chip values without losing zero', () => {
    expect(render({value: 0}).textContent).toBe('0')
  })

  it('renders record properties with translated labels and escapes user text', () => {
    const host = render({text: '<img src=x onerror=alert(1)>', time: 0})
    expect(host.querySelector('dt')?.textContent).toBe('Text')
    expect(host.querySelector('dd')?.textContent).toBe('<img src=x onerror=alert(1)>')
    expect(host.querySelector('img')).toBeNull()
    expect(host.querySelectorAll('dd')[1].textContent).toBe('0')
  })

  it('keeps properties alongside a value property', () => {
    expect(render({value: 'a', text: 'b'}).querySelectorAll('dt')).toHaveLength(2)
  })
})
