#!/usr/bin/env node
/**
 * Prepare an isolated MediaChips profile for backend benchmarks.
 * Does not touch user profiles under Application Support.
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../..')

function parseArgs(argv) {
  const args = {
    profile: path.join('/tmp', 'mc-audit-profile'),
    fixture: '',
    libId: 'benchlib',
    port: 12421,
  }
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i]
    if (a === '--profile' && argv[i + 1]) args.profile = path.resolve(argv[++i])
    else if (a === '--fixture' && argv[i + 1]) args.fixture = path.resolve(argv[++i])
    else if (a === '--lib-id' && argv[i + 1]) args.libId = argv[++i]
    else if (a === '--port' && argv[i + 1]) args.port = Number(argv[++i])
  }
  if (!args.fixture) {
    console.error('Usage: setup-audit-profile.mjs --fixture /tmp/mc-audit/media-10000.sqlite [--profile DIR] [--port N]')
    process.exit(1)
  }
  return args
}

export function setupAuditProfile(options) {
  const libDir = path.join(options.profile, 'databases', options.libId)
  fs.mkdirSync(path.join(options.profile, 'logs'), { recursive: true })
  fs.mkdirSync(libDir, { recursive: true })

  const dbDest = path.join(libDir, 'db.sqlite')
  fs.copyFileSync(options.fixture, dbDest)
  for (const suffix of ['-wal', '-shm']) {
    const wal = `${options.fixture}${suffix}`
    if (fs.existsSync(wal)) fs.copyFileSync(wal, `${dbDest}${suffix}`)
  }

  const config = {
    port: options.port,
    databases: [
      {
        id: options.libId,
        name: 'Benchmark library',
        active: true,
        createdAt: Date.now(),
      },
    ],
    passwordProtection: 0,
    phrase: '',
    allowLanAccess: 0,
  }
  fs.writeFileSync(path.join(options.profile, 'config.json'), `${JSON.stringify(config, null, 2)}\n`)

  return {
    profile: options.profile,
    dbPath: dbDest,
    port: options.port,
    configPath: path.join(options.profile, 'config.json'),
  }
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith('setup-audit-profile.mjs')) {
  const args = parseArgs(process.argv.slice(2))
  const result = setupAuditProfile(args)
  console.log(JSON.stringify(result, null, 2))
}