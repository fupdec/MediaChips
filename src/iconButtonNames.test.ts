import {readdirSync, readFileSync} from 'node:fs'
import {join} from 'node:path'
import {parse} from '@vue/compiler-sfc'
import {expect, it} from 'vitest'

type Node = {
  type: number
  tag?: string
  content?: unknown
  props?: Array<{type: number; name: string; arg?: {content?: string}}>
  children?: Node[]
  loc: {start: {line: number}}
}

const ELEMENT = 1
const TEXT = 2
const INTERPOLATION = 5
const ATTRIBUTE = 6
const SILENT_TAGS = new Set(['v-icon', 'v-tooltip', 'v-menu', 'v-badge', 'v-progress-circular', 'svg'])

const has = (node: Node, name: string) => Boolean(node.props?.some(prop =>
  prop.type === ATTRIBUTE ? prop.name === name : prop.name === 'bind' && prop.arg?.content === name))

/** Text shown only under a condition does not count: the button is nameless in the other state. */
const hasText = (node: Node): boolean => Boolean(node.children?.some(child =>
  child.type === INTERPOLATION
  || (child.type === TEXT && String(child.content).trim() !== '')
  || (child.type === ELEMENT && !SILENT_TAGS.has(child.tag ?? '')
    && !child.props?.some(prop => prop.name === 'if') && hasText(child))))

function findNameless(source: string): number[] {
  const lines: number[] = []
  const visit = (node: Node) => {
    if (node.type === ELEMENT && (node.tag === 'v-btn' || node.tag === 'button')
      && !['aria-label', 'aria-labelledby', 'title', 'text', 'aria-hidden', 'hidden'].some(name => has(node, name))
      && (node.tag === 'button' || has(node, 'icon'))
      && !hasText(node)) lines.push(node.loc.start.line)
    node.children?.forEach(visit)
  }
  const ast = parse(source).descriptor.template?.ast as unknown as Node | undefined
  if (ast) visit(ast)
  return lines
}

it('recognizes nameless icon buttons', () => {
  const wrap = (html: string) => findNameless(`<template>${html}</template>`)
  expect(wrap('<v-btn icon><v-icon>mdi-close</v-icon></v-btn>')).toHaveLength(1)
  expect(wrap('<v-btn icon v-tooltip:top="x"><v-icon>mdi-close</v-icon></v-btn>')).toHaveLength(1)
  expect(wrap('<v-btn :icon="small"><span v-if="!small">{{ x }}</span></v-btn>')).toHaveLength(1)
  expect(wrap('<v-btn icon :aria-label="x"><v-icon>mdi-close</v-icon></v-btn>')).toHaveLength(0)
  expect(wrap('<button>{{ x }}</button>')).toHaveLength(0)
})

// A tooltip only describes a button: screen readers still announce just "button" without a name.
it('gives every icon button a name', () => {
  const nameless: string[] = []
  let files = 0
  for (const root of ['src', 'packages']) {
    for (const file of readdirSync(join(process.cwd(), root), {recursive: true, encoding: 'utf8'})) {
      if (!file.endsWith('.vue') || file.includes('node_modules')) continue
      files++
      const source = readFileSync(join(process.cwd(), root, file), 'utf8')
      nameless.push(...findNameless(source).map(line => `${root}/${file}:${line}`))
    }
  }
  expect(files).toBeGreaterThan(100)
  expect(nameless).toEqual([])
  // Parses every template in the repo; a loaded CI runner needs more than the default 5 s.
}, 30_000)
