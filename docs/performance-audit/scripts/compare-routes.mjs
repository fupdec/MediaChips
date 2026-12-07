#!/usr/bin/env node
/**
 * Compare Express mount prefixes (master) vs Axum routes (rust-backend).
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const auditRoot = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../..')
const masterRoot = process.env.MC_AUDIT_MASTER_ROOT
  || path.resolve(auditRoot, '../mediaChips-audit-master')
const rustRoot = process.env.MC_AUDIT_RUST_ROOT
  || path.resolve(auditRoot, '../mediaChips-audit-rust')

function nodePrefixes() {
  const registerPath = path.join(masterRoot, 'app/server/registerRoutes.ts')
  const text = fs.readFileSync(registerPath, 'utf8')
  const mounts = new Set()
  const re = /routeFile:\s*'([^']+)'/g
  let m
  while ((m = re.exec(text)) !== null) {
    const file = m[1].replace(/\.routes$/, '.routes.ts')
    const base = file.replace(/\.routes\.ts$/, '')
    mounts.add(`/api/${base.replace(/\.routes$/, '')}`)
  }
  // Normalize Task paths (tasks/* vs Task)
  const files = fs.readdirSync(path.join(masterRoot, 'api/routes'), { recursive: true })
    .filter(f => String(f).endsWith('.routes.ts'))
  for (const file of files) {
    const rel = String(file).replace(/\.routes\.ts$/, '').replace(/\\/g, '/')
    const parts = rel.split('/')
    const name = parts[parts.length - 1]
    mounts.add(`/api/${name}`)
  }
  return { mounts: [...mounts].sort(), routeFiles: files.length }
}

function rustPaths() {
  const mainPath = path.join(rustRoot, 'crates/mc-backend/src/main.rs')
  const text = fs.readFileSync(mainPath, 'utf8')
  const paths = new Set()
  const re = /\.route\(\s*"([^"]+)"/g
  let m
  while ((m = re.exec(text)) !== null) paths.add(m[1])
  return [...paths].sort()
}

function prefixOf(route) {
  const parts = route.split('/').filter(Boolean)
  if (parts[0] !== 'api') return route
  if (parts.length >= 2) return `/api/${parts[1]}`
  return '/api'
}

function main() {
  const node = nodePrefixes()
  const rust = rustPaths()
  const rustPrefixes = new Set(rust.map(prefixOf))

  const missingInRust = node.mounts.filter(p => !rustPrefixes.has(p))
  const rustOnly = [...rustPrefixes].filter(p => p.startsWith('/api/') && !node.mounts.includes(p))

  const report = {
    masterRoot,
    rustRoot,
    nodeRouteFiles: node.routeFiles,
    nodeMountCount: node.mounts.length,
    rustRouteCount: rust.length,
    rustPrefixCount: rustPrefixes.size,
    missingInRust,
    rustOnlyPrefixes: rustOnly.sort(),
  }
  console.log(JSON.stringify(report, null, 2))
}

main()