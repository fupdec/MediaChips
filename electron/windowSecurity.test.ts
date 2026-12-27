import {EventEmitter} from 'node:events'
import {readFileSync} from 'node:fs'
import type {WebContents} from 'electron'
import ts from 'typescript'
import {expect, it, vi} from 'vitest'
import {bindNavigationGuard} from './navigationGuard'

vi.mock('electron', () => ({shell: {}}))

it.each(['mainWindow', 'playerWindow', 'loadingWindow'])('checks static preferences in %s', name => {
  const file = `electron/${name}.ts`
  const source = ts.createSourceFile(file, readFileSync(file, 'utf8'), ts.ScriptTarget.Latest)
  let count = 0
  function visit(node: ts.Node) {
    if (ts.isPropertyAssignment(node) && node.name.getText(source) === 'webPreferences') {
      count++
      const prefs = node.initializer
      if (!ts.isObjectLiteralExpression(prefs)) throw new Error('Expected explicit webPreferences')
      const values = new Map<string, string>()
      for (const prop of prefs.properties) {
        if (!ts.isPropertyAssignment(prop) || !ts.isIdentifier(prop.name)) {
          throw new Error(`Expected explicit preference: ${prop.getText(source)}`)
        }
        values.set(prop.name.text, prop.initializer.getText(source))
      }
      expect(Object.fromEntries(values)).toMatchObject({
        sandbox: 'true', contextIsolation: 'true', webSecurity: 'true', nodeIntegration: 'false',
      })
    }
    ts.forEachChild(node, visit)
  }
  visit(source)
  expect(count).toBeGreaterThan(0)
})

it('hardens the port prompt window', () => {
  const source = readFileSync('app/server/promptPort.ts', 'utf8')
  expect(source).toContain('sandbox: true')
  expect(source).toContain('contextIsolation: true')
  expect(source).toContain('nodeIntegration: false')
  expect(source).toContain('promptPortPreload.js')
  expect(source).not.toContain('ipcRenderer')
  expect(source).toContain('promptPortAPI')
})

function setup() {
  const contents = Object.assign(new EventEmitter(), {setWindowOpenHandler: vi.fn()})
  const open = vi.fn()
  bindNavigationGuard(contents as unknown as WebContents, () => 'https://app.test/', open)
  return {contents, open, preventDefault: vi.fn()}
}

it.each(['will-navigate', 'will-redirect'])('restricts %s to the app origin', event => {
  const {contents, open, preventDefault} = setup()
  contents.emit(event, {preventDefault}, 'https://app.test/library')
  expect(preventDefault).not.toHaveBeenCalled()
  contents.emit(event, {preventDefault}, 'file:///example')
  expect(preventDefault).toHaveBeenCalledOnce()
  expect(open).not.toHaveBeenCalled()
  contents.emit(event, {preventDefault}, 'https://outside.test/')
  expect(preventDefault).toHaveBeenCalledTimes(2)
  expect(open).toHaveBeenCalledTimes(event === 'will-navigate' ? 1 : 0)
})

it('denies webviews and hands external HTTPS popups to the browser', () => {
  const {contents, open, preventDefault} = setup()
  contents.emit('will-attach-webview', {preventDefault})
  expect(preventDefault).toHaveBeenCalledOnce()
  const url = 'https://outside.test/'
  expect(contents.setWindowOpenHandler.mock.calls[0][0]({url})).toEqual({action: 'deny'})
  expect(open).toHaveBeenCalledWith(url)
})
