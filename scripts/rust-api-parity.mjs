#!/usr/bin/env node
/**
 * Inventory Node api/routes *.routes.ts paths vs Axum .route("/api/...")
 * registrations in crates/mc-backend/src/main.rs.
 *
 * Param names are normalized (:id / {mediaId} -> {}), so this is a hole
 * detector (e.g. MediaCopies) rather than a strict name match.
 *
 * Usage:
 *   node scripts/rust-api-parity.mjs
 *   node scripts/rust-api-parity.mjs --json
 *   node scripts/rust-api-parity.mjs --fail-on-missing
 */
import fs from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const DEFAULT_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const NODE_GLOB_ROOT = 'api/routes'
const RUST_MAIN = path.join('crates', 'mc-backend', 'src', 'main.rs')

const ROUTER_METHOD_RE = /\brouter\.(get|post|put|delete|patch|head|all)\(\s*['"`]([^'"`]*)['"`]/g
const REGISTER_HELPER_RE = /\bregister\(\s*['"`](?:get|post|put|delete|patch|head|all)['"`]\s*,\s*['"`]([^'"`]+)['"`]/g
const APP_USE_RE = /\bapp\.use\(\s*['"`]([^'"`]+)['"`]/g
const ROUTER_USE_RE = /\brouter\.use\(\s*['"`]([^'"`]+)['"`]\s*,\s*([A-Za-z_$][\w$]*)/g
const IMPORT_RE = /\bimport\s+(?:\{([^}]+)\}|([A-Za-z_$][\w$]*))\s+from\s+['"]([^'"]+)['"]/g
const RUST_ROUTE_RE = /\.route\(\s*"([^"]+)"/g

/** Collapse Express `:id` and Axum `{id}` / `{*rest}` to `{}` for comparison. */
export function normalizeApiPath(raw) {
  let value = String(raw || '').split('?')[0].trim()
  if (!value) return ''
  value = value.replace(/\\/g, '/')
  if (!value.startsWith('/')) value = `/${value}`
  value = value.replace(/\/{2,}/g, '/')
  if (value.length > 1) value = value.replace(/\/+$/, '')
  return value
    .replace(/:[A-Za-z_][\w]*/g, '{}')
    .replace(/\{[*^]?[^}]+\}/g, '{}')
}

export function joinApiPath(base, relative = '') {
  const left = normalizeApiPath(base)
  if (!relative || relative === '/') return left
  const right = relative.startsWith('/') ? relative : `/${relative}`
  return normalizeApiPath(`${left}${right}`)
}

function listRouteFiles(root) {
  const dir = path.join(root, NODE_GLOB_ROOT)
  const out = []
  const walk = (absolute) => {
    for (const entry of fs.readdirSync(absolute, {withFileTypes: true})) {
      const next = path.join(absolute, entry.name)
      if (entry.isDirectory()) walk(next)
      else if (entry.isFile() && entry.name.endsWith('.routes.ts')) out.push(next)
    }
  }
  walk(dir)
  return out.sort()
}

function parseImports(filePath, text) {
  const imports = new Map()
  for (const match of text.matchAll(IMPORT_RE)) {
    const names = match[1]
      ? match[1].split(',').map((part) => part.trim().split(/\s+as\s+/).pop()).filter(Boolean)
      : [match[2]].filter(Boolean)
    let spec = match[3]
    if (!spec.startsWith('.')) continue
    if (!spec.endsWith('.ts')) spec = `${spec}.ts`
    const resolved = path.normalize(path.join(path.dirname(filePath), spec))
    for (const name of names) imports.set(name, resolved)
  }
  return imports
}

function relativeRoutesIn(text) {
  const paths = []
  for (const match of text.matchAll(ROUTER_METHOD_RE)) paths.push(match[2] || '/')
  for (const match of text.matchAll(REGISTER_HELPER_RE)) paths.push(match[1] || '/')
  return paths
}

function collectNodePathsFromFile(filePath, mountPrefix, visited, paths) {
  const key = `${filePath}::${mountPrefix || ''}`
  if (visited.has(key)) return
  visited.add(key)

  const text = fs.readFileSync(filePath, 'utf8')
  const imports = parseImports(filePath, text)
  const relatives = relativeRoutesIn(text)
  const appMounts = [...text.matchAll(APP_USE_RE)].map((match) => match[1])
  const nested = [...text.matchAll(ROUTER_USE_RE)].map((match) => ({
    mount: match[1],
    name: match[2],
  }))

  const bases = mountPrefix
    ? [mountPrefix]
    : appMounts.filter((mount) => mount.startsWith('/api'))

  for (const base of bases) {
    for (const relative of relatives) paths.add(joinApiPath(base, relative))
    for (const nest of nested) {
      const child = imports.get(nest.name)
      if (!child || !fs.existsSync(child)) continue
      collectNodePathsFromFile(child, joinApiPath(base, nest.mount), visited, paths)
    }
  }
}

/** Absolute normalized `/api/...` paths declared under `api/routes`. */
export function extractNodeApiPaths(root = DEFAULT_ROOT) {
  const paths = new Set()
  const visited = new Set()
  for (const file of listRouteFiles(root)) {
    collectNodePathsFromFile(file, null, visited, paths)
  }
  return [...paths].filter((p) => p.startsWith('/api')).sort()
}

/**
 * Absolute normalized `/api/...` paths from Axum `.route("...")` in main.rs.
 * Catch-all stubs (`{*rest}`) are omitted so they do not fake coverage.
 */
export function extractRustApiPaths(root = DEFAULT_ROOT) {
  const mainPath = path.join(root, RUST_MAIN)
  const text = fs.readFileSync(mainPath, 'utf8')
  const paths = new Set()
  for (const match of text.matchAll(RUST_ROUTE_RE)) {
    const raw = match[1]
    if (!raw.startsWith('/api')) continue
    if (/\{\*/.test(raw)) continue
    paths.add(normalizeApiPath(raw))
  }
  return [...paths].sort()
}

export function compareRustApiParity(root = DEFAULT_ROOT) {
  const node = extractNodeApiPaths(root)
  const rust = extractRustApiPaths(root)
  const rustSet = new Set(rust)
  const nodeSet = new Set(node)
  const missing = node.filter((p) => !rustSet.has(p))
  const extra = rust.filter((p) => !nodeSet.has(p))
  const matched = node.filter((p) => rustSet.has(p))
  return {
    nodeCount: node.length,
    rustCount: rust.length,
    matchedCount: matched.length,
    missing,
    extra,
    matched,
  }
}

function printSection(title, items) {
  console.log(`${title} (${items.length})`)
  if (!items.length) {
    console.log('  (none)')
    return
  }
  for (const item of items) console.log(`  ${item}`)
}

export function formatParityReport(result) {
  const lines = [
    `Node api/routes paths: ${result.nodeCount}`,
    `Rust main.rs /api paths: ${result.rustCount}`,
    `Matched: ${result.matchedCount}`,
    `Missing (in Node, not in Rust): ${result.missing.length}`,
    `Extra (in Rust, not in api/routes): ${result.extra.length}`,
  ]
  return lines.join('\n')
}

function main(argv = process.argv.slice(2)) {
  const json = argv.includes('--json')
  const failOnMissing = argv.includes('--fail-on-missing')
  const rootFlag = argv.findIndex((arg) => arg === '--root')
  const root = rootFlag >= 0 && argv[rootFlag + 1] ? path.resolve(argv[rootFlag + 1]) : DEFAULT_ROOT
  const result = compareRustApiParity(root)

  if (json) {
    console.log(JSON.stringify(result, null, 2))
  } else {
    console.log(formatParityReport(result))
    console.log('')
    printSection('Missing', result.missing)
    console.log('')
    printSection('Extra', result.extra)
    console.log('')
    console.log('Param segments normalized to {}; catch-all Rust stubs omitted.')
    console.log('Extra often includes builtins outside api/routes (ping, db/*, get-file, …).')
  }

  if (failOnMissing && result.missing.length) process.exit(1)
}

const isDirectRun = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
if (isDirectRun) main()
