import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createRequire } from 'node:module'
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { checksumLines, digest, publish, validateArtifacts, verificationNotes } from './publish-release.mjs'
const { load, dump } = createRequire(import.meta.url)('js-yaml')

function fixture(t) {
  const root = mkdtempSync(path.join(tmpdir(), 'release-test-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  for (const [platform, meta, ext] of [['Windows', 'latest.yml', 'exe'], ['macOS', 'latest-mac.yml', 'zip'], ['Linux', 'latest-linux.yml', 'AppImage']]) {
    const dir = path.join(root, `release-${platform}`)
    mkdirSync(dir)
    const name = `app-${platform}.${ext}`
    const file = path.join(dir, name)
    writeFileSync(file, platform)
    writeFileSync(path.join(dir, meta), dump({ version: '1.2.3', files: [{ url: name, sha512: digest(file), size: platform.length }], path: name, sha512: digest(file) }))
  }
  return root
}

test('release requires reusable CI and all platform builds, with scoped downloads and serialization', () => {
  const release = load(readFileSync('.github/workflows/release.yml', 'utf8'))
  const ci = load(readFileSync('.github/workflows/ci.yml', 'utf8'))
  assert.ok('workflow_call' in ci.on)
  assert.deepEqual(Object.keys(ci.jobs).sort(), ['e2e', 'lint', 'pack', 'typecheck', 'unit-tests'])
  assert.equal(release.jobs.checks.uses, './.github/workflows/ci.yml')
  assert.deepEqual(release.jobs.build.needs, ['checks', 'mpv-x64'])
  assert.equal(release.jobs['mpv-x64'].needs, 'checks')
  // Homebrew has no Intel bottles: `brew install mpv` would compile for hours and time out.
  const mpvSteps = release.jobs['mpv-x64'].steps
  assert.ok(!mpvSteps.some(step => step.run?.includes('brew ')))
  const mpvSource = mpvSteps.find(step => step.env?.MPV_ASSET)
  assert.match(mpvSource.env.MPV_SHA256, /^[0-9a-f]{64}$/)
  assert.match(mpvSource.run, /shasum -a 256 -c/)
  assert.deepEqual(release.jobs.publish.needs, ['checks', 'build'])
  assert.equal(release.concurrency['cancel-in-progress'], false)
  assert.equal(release.concurrency.group, 'release-${{ github.ref }}')
  assert.equal(release.permissions.contents, 'read')
  assert.equal(release.jobs.publish.permissions.contents, 'write')
  const download = release.jobs.publish.steps.find(step => step.uses?.startsWith('actions/download-artifact'))
  assert.equal(download.with.pattern, 'release-*')
  assert.equal(download.with['merge-multiple'], false)
})

test('validates versions, hashes, missing files and colliding platform assets before publication', t => {
  const root = fixture(t)
  assert.equal(validateArtifacts(root, '1.2.3').size, 6)
  assert.throws(() => validateArtifacts(root, '9.0.0'), /Version mismatch/)
  const file = path.join(root, 'release-Windows/app-Windows.exe')
  writeFileSync(file, 'corrupt')
  assert.throws(() => validateArtifacts(root, '1.2.3'), /SHA512 mismatch/)
  rmSync(file)
  assert.throws(() => validateArtifacts(root, '1.2.3'), /Missing update artifact/)
  writeFileSync(path.join(root, 'release-Windows/app-Linux.AppImage'), 'duplicate')
  assert.throws(() => validateArtifacts(root, '1.2.3'), /Duplicate artifact/)
})

function fakeGh(files, release, failUpload) {
  const calls = []
  const gh = args => {
    calls.push(args)
    if (args.includes('--jq')) return 'commit'
    if (args[0] === 'api' && args.at(-1).endsWith('/releases')) return JSON.stringify([release ? [release] : []])
    if (args[0] === 'api' && args.at(-1).endsWith('/assets')) return JSON.stringify([[{ id: 1, name: 'old.exe' }, { id: 2, name: 'latest.yml' }]])
    if (args[1] === 'upload' && failUpload) throw new Error('network failure')
    if (args[1] === 'download') {
      const name = args[args.indexOf('--pattern') + 1]
      copyFileSync(files.get(name), path.join(args.at(-1), name))
    }
    return ''
  }
  return { gh, calls }
}

test('draft created first; installers uploaded and verified before metadata; publish last', t => {
  const files = validateArtifacts(fixture(t), '1.2.3')
  const { gh, calls } = fakeGh(files)
  publish({ tag: 'v1.2.3', sha: 'commit', files, gh })
  assert.ok(calls.find(args => args[1] === 'create').includes('--draft'))
  const uploads = calls.filter(args => args[1] === 'upload')
  assert.ok(uploads.slice(0, 3).every(args => !args.at(-1).endsWith('.yml')))
  assert.ok(uploads.slice(3).every(args => args.at(-1).endsWith('.yml')))
  assert.ok(calls.findIndex(args => args[1] === 'download') < calls.findIndex(args => args[1] === 'upload' && args.at(-1).endsWith('.yml')))
  assert.ok(calls.at(-1).includes('--draft=false'))
})

test('public or foreign draft rejected without mutations; failed upload stays draft; retry cleans metadata first', t => {
  const files = validateArtifacts(fixture(t), '1.2.3')
  for (const release of [{ draft: false }, { draft: true, target_commitish: 'other' }]) {
    const { gh, calls } = fakeGh(files, { tag_name: 'v1.2.3', ...release })
    assert.throws(() => publish({ tag: 'v1.2.3', sha: 'commit', files, gh }), /refusing/)
    assert.ok(calls.every(args => args[0] === 'api' && !args.includes('DELETE')))
  }
  const { gh, calls } = fakeGh(files, { id: 7, tag_name: 'v1.2.3', draft: true, target_commitish: 'commit' }, true)
  assert.throws(() => publish({ tag: 'v1.2.3', sha: 'commit', files, gh }), /network failure/)
  assert.ok(calls.find(args => args.includes('DELETE')).at(-1).endsWith('/2'))
  assert.ok(!calls.some(args => args.includes('--draft=false')))
})

test('metadata upload failure and mismatched remote bytes never publish', t => {
  const files = validateArtifacts(fixture(t), '1.2.3')
  for (const failure of ['metadata', 'bytes', 'tag']) {
    const fake = fakeGh(files)
    let tagReads = 0
    const gh = args => {
      if (failure === 'metadata' && args[1] === 'upload' && args.at(-1).endsWith('.yml')) throw new Error('metadata failed')
      if (failure === 'tag' && args.includes('--jq') && ++tagReads === 2) return 'moved'
      const result = fake.gh(args)
      if (failure === 'bytes' && args[1] === 'download') writeFileSync(path.join(args.at(-1), args[args.indexOf('--pattern') + 1]), 'wrong bytes')
      return result
    }
    assert.throws(() => publish({ tag: 'v1.2.3', sha: 'commit', files, gh }))
    assert.ok(!fake.calls.some(args => args.includes('--draft=false')))
  }
})

test('checksum list covers installers only and matches sha256sum format', t => {
  const root = fixture(t)
  const files = validateArtifacts(root, '1.2.3')
  files.set('app-Windows.exe.blockmap', path.join(root, 'release-Windows/app-Windows.exe'))
  const lines = checksumLines(files).trimEnd().split('\n')
  assert.deepEqual(lines.map(line => line.split('  ')[1]), ['app-Linux.AppImage', 'app-macOS.zip', 'app-Windows.exe'])
  for (const line of lines) {
    const [hash, name] = line.split('  ')
    assert.match(hash, /^[0-9a-f]{64}$/)
    assert.equal(hash, digest(files.get(name), 'sha256', 'hex'))
  }
  assert.match(verificationNotes('o/r'), /gh attestation verify <file> --repo o\/r/)
})

test('release builds attest installer provenance with scoped permissions', () => {
  const release = load(readFileSync('.github/workflows/release.yml', 'utf8'))
  assert.deepEqual(release.jobs.build.permissions, { contents: 'read', 'id-token': 'write', attestations: 'write' })
  const step = release.jobs.build.steps.find(item => item.uses?.startsWith('actions/attest-build-provenance'))
  assert.ok(step)
  assert.match(step.with['subject-path'], /dist-assets\/\*\.exe/)
  assert.equal(release.jobs.publish.permissions.contents, 'write')
  assert.equal(release.jobs.publish.permissions.attestations, undefined)
})

test('every new headline feature in the changelog has a What\'s new card or an explicit skip', () => {
  const changelog = readFileSync('CHANGELOG.md', 'utf8')
  const sections = changelog.split(/^## /m).slice(1)
  const bolds = section => {
    const added = /^### Added\n([\s\S]*?)(?=^### |(?![\s\S]))/m.exec(section)?.[1] ?? ''
    return [...added.matchAll(/^- \*\*(.+?)\*\*/gm)].map(m => m[1].trim())
  }
  // The release being prepared: [Unreleased] while it has headline features, else the newest version.
  const current = sections.find(s => s.startsWith('[Unreleased]') && bolds(s).length) ?? sections.find(s => !s.startsWith('[Unreleased]'))
  const source = readFileSync('src/services/whatsNewHighlights.ts', 'utf8')
  const quoted = text => [...text.matchAll(/'((?:[^'\\]|\\.)*)'/g)].map(m => m[1].replace(/\\(.)/g, '$1'))
  const covered = [...source.matchAll(/changelogTitle:\s*('(?:[^'\\]|\\.)*')/g)].flatMap(m => quoted(m[1]))
  const skipped = quoted(/WHATS_NEW_SKIPPED_CHANGELOG_TITLES[^=]*=\s*\[([\s\S]*?)\]/.exec(source)?.[1] ?? '')
  assert.ok(covered.length > 0, 'no changelogTitle found in whatsNewHighlights.ts')
  const missing = bolds(current).filter(title => ![...covered, ...skipped].includes(title))
  assert.deepEqual(missing, [], 'add a card to WHATS_NEW_HIGHLIGHTS (changelogTitle) or list the title in WHATS_NEW_SKIPPED_CHANGELOG_TITLES')
})

test('desktop builds include the bundled chip recipe catalog and every recipe', () => {
  const pkg = JSON.parse(readFileSync('package.json', 'utf8'))
  assert.ok(pkg.build.files.includes('chip-recipes/index.json'))
  assert.ok(pkg.build.files.includes('chip-recipes/recipes/*.chiprecipe.json'))
  const catalog = JSON.parse(readFileSync('chip-recipes/index.json', 'utf8'))
  for (const recipe of catalog.recipes) {
    assert.doesNotThrow(() => JSON.parse(readFileSync(path.join('chip-recipes', recipe.path), 'utf8')))
  }
})

// `npm ci` on another OS fails when the lockfile only lists the native packages of the machine that wrote it.
test('package-lock.json lists the native packages of every platform, with integrity hashes', () => {
  const packages = JSON.parse(readFileSync('package-lock.json', 'utf8')).packages
  const resolves = (from, name) => {
    for (let base = from; ; base = base.slice(0, Math.max(0, base.lastIndexOf('/node_modules/')))) {
      if (packages[`${base ? `${base}/` : ''}node_modules/${name}`]) return true
      if (!base) return false
    }
  }
  const missing = Object.entries(packages).flatMap(([from, pkg]) =>
    Object.keys(pkg.optionalDependencies ?? {}).filter(name => !resolves(from, name)).map(name => `${from} -> ${name}`))
  assert.deepEqual(missing, [], 'regenerate package-lock.json without node_modules (npm/cli#4828)')
  const unverified = Object.entries(packages)
    .filter(([key, pkg]) => key.includes('node_modules/') && !pkg.link && !pkg.inBundle && !pkg.integrity)
    .map(([key]) => key)
  assert.deepEqual(unverified, [])
})
