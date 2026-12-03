#!/usr/bin/env node
/**
 * Packaging entry.
 *
 * Channels:
 * 1. **Standard** — adult bundled, requires activation key. `npm run dist`
 * 2. **SFW / store smoke** — adult not bundled; still requires key. `npm run dist:store`
 * 3. **Microsoft Store AppX** — adult not bundled + license bypass. `npm run dist:msstore`
 *    (`MEDIA_CHIPS_SFW=1` + `MEDIA_CHIPS_MSSTORE=1`)
 *
 * macOS signing (optional): set MEDIA_CHIPS_MAC_SIGN=1 (or CSC_LINK / CSC_NAME) plus
 * Apple notarization env vars — see build/mac-signing.env.example (a local copy at
 * build/mac-signing.env is loaded automatically for mac builds). Without that,
 * builds stay ad-hoc (`identity: "-"` in package.json).
 */
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'fs'
import {spawnSync} from 'child_process'
import {dirname, join} from 'path'
import {fileURLToPath} from 'url'
import {pruneNativeBinaries, resolveDistTarget} from './prune-native-binaries.mjs'
import {
  applyMacDeveloperIdSigning,
  hasAppleNotarizeCredentials,
  LOCAL_MAC_SIGNING_ENV,
  wantsMacDeveloperIdSign,
  withLocalMacSigningEnv,
} from './mac-signing.mjs'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const args = process.argv.slice(2)
/** Microsoft Store AppX package (Partner Center). */
const msStoreTarget = args.includes('--msstore')
  || String(process.env.MEDIA_CHIPS_MSSTORE || '').trim() === '1'
const storeBuild = String(process.env.MEDIA_CHIPS_SFW || '').trim() === '1'
  || args.includes('--sfw')
  || args.includes('--store')
  || msStoreTarget

function readFlag(name) {
  return args.includes(name)
}

function readOption(name, fallback) {
  const index = args.indexOf(name)
  if (index === -1) return fallback
  return args[index + 1] ?? fallback
}

function run(command, commandArgs = [], env = process.env) {
  const result = spawnSync(command, commandArgs, {
    cwd: root,
    stdio: 'inherit',
    shell: true,
    env,
  })

  if (result.status !== 0) {
    process.exit(result.status ?? 1)
  }
}

function restoreCompiledFlagSources() {
  // Compile bakes flags into shared/*.js for the asar; reset .ts so the tree stays clean.
  writeFileSync(
    join(root, 'shared/sfwCompiled.ts'),
    [
      '/**',
      ' * Overwritten by `scripts/compile.mjs` when MEDIA_CHIPS_SFW=1 (adult-strip channel).',
      ' * Packaged Electron apps do not inherit that env var, so the flag must be baked in.',
      ' */',
      'export const SFW_COMPILED = false',
      '',
    ].join('\n'),
    'utf8',
  )
  writeFileSync(
    join(root, 'shared/msStoreCompiled.ts'),
    [
      '/**',
      ' * Overwritten by `scripts/compile.mjs` when MEDIA_CHIPS_MSSTORE=1.',
      ' * Packaged AppX does not inherit that env var, so the flag must be baked in.',
      ' * Only Microsoft Store builds use this — not general SFW/smoke.',
      ' */',
      'export const MSSTORE_COMPILED = false',
      '',
    ].join('\n'),
    'utf8',
  )
}

const target = resolveDistTarget(args)
// Only mac builds read the local signing file: its CSC_LINK would otherwise be used to sign Windows builds.
const macBuild = target === 'mac' || readFlag('--mac')
const localMacSigning = macBuild ? withLocalMacSigningEnv(root, process.env) : {env: process.env, loaded: false}
if (localMacSigning.loaded) console.log(`[dist] loaded ${LOCAL_MAC_SIGNING_ENV}`)
const childEnv = {
  ...localMacSigning.env,
  ...(storeBuild ? {MEDIA_CHIPS_SFW: '1'} : {}),
  ...(msStoreTarget ? {MEDIA_CHIPS_SFW: '1', MEDIA_CHIPS_MSSTORE: '1'} : {}),
}

if (msStoreTarget) {
  console.log('[dist] Microsoft Store AppX — adult stripped + license bypass (MEDIA_CHIPS_MSSTORE=1)')
} else if (storeBuild) {
  console.log('[dist] SFW/store smoke (MEDIA_CHIPS_SFW=1) — adult not bundled; activation key still required')
} else {
  console.log('[dist] Standard channel — adult plugin bundled; activation key required')
}

run('node', ['scripts/compile.mjs', 'artifacts'], childEnv)
if (storeBuild || msStoreTarget) {
  restoreCompiledFlagSources()
  const bakedSfw = readFileSync(join(root, '.backend-build/shared/sfwCompiled.js'), 'utf8')
  if (!/\bSFW_COMPILED\s*=\s*true\b/.test(bakedSfw) && !/exports\.SFW_COMPILED\s*=\s*true/.test(bakedSfw)) {
    console.error('[dist] .backend-build/shared/sfwCompiled.js was not baked with SFW_COMPILED=true')
    process.exit(1)
  }
  console.log('[dist] verified .backend-build/shared/sfwCompiled.js has SFW_COMPILED=true')
}
if (msStoreTarget) {
  const bakedMs = readFileSync(join(root, '.backend-build/shared/msStoreCompiled.js'), 'utf8')
  if (!/\bMSSTORE_COMPILED\s*=\s*true\b/.test(bakedMs) && !/exports\.MSSTORE_COMPILED\s*=\s*true/.test(bakedMs)) {
    console.error('[dist] .backend-build/shared/msStoreCompiled.js was not baked with MSSTORE_COMPILED=true')
    process.exit(1)
  }
  console.log('[dist] verified .backend-build/shared/msStoreCompiled.js has MSSTORE_COMPILED=true')
}
run('npm', ['run', 'build:app'], childEnv)
run('node', ['.scripts-build/download-parser-model.js'], childEnv)
run('node', ['.scripts-build/download-face-models.js'], childEnv)
run('node', ['scripts/ensure-electron-native.mjs', '--force'], childEnv)
pruneNativeBinaries(target)

// Native mpv player (macOS): build the addon and bundle libmpv per architecture. Best effort — a
// missing Homebrew libmpv or an architecture without libraries just ships the app without it.
// Release CI sets MEDIA_CHIPS_REQUIRE_MPV=1 so a missing player fails the build instead.
if (process.platform === 'darwin' && (target === 'mac' || readFlag('--mac') || readFlag('--dir'))) {
  const hostArch = process.arch === 'arm64' ? 'arm64' : 'x64'
  const flagged = ['arm64', 'x64'].filter(name => readFlag(`--${name}`))
  const macArchs = flagged.length ? flagged : readFlag('--dir') ? [hostArch] : ['arm64', 'x64']
  const addon = spawnSync('npm', ['run', 'spike:mpv-native:build'], {cwd: root, stdio: 'inherit', shell: true, env: childEnv})
  const requireMpv = process.env.MEDIA_CHIPS_REQUIRE_MPV === '1'
  if (addon.status !== 0) {
    console.warn('[dist] mpvview.node build failed; the native player will not be bundled')
    if (requireMpv) process.exit(1)
  }
  // CI builds the Intel bundle on a native Intel runner (Homebrew does not install under Rosetta).
  const prebuiltX64 = process.env.MEDIA_CHIPS_MPV_PREBUILT_X64 === '1'
  for (const name of macArchs) {
    if (name === 'x64' && prebuiltX64) {
      if (!existsSync(join(root, '.mpv-build', 'x64', 'libmpv.2.dylib'))) {
        console.error('[dist] MEDIA_CHIPS_MPV_PREBUILT_X64=1 but .mpv-build/x64/libmpv.2.dylib is missing')
        process.exit(1)
      }
      console.log('[dist] using the prebuilt Intel libmpv bundle')
      continue
    }
    const bundle = spawnSync('node', ['scripts/bundle-libmpv.mjs', ...(requireMpv ? [] : ['--optional']), '--arch', name], {cwd: root, stdio: 'inherit', env: childEnv})
    if (requireMpv && bundle.status !== 0) {
      console.error(`[dist] native mpv player for ${name} is required but could not be bundled`)
      process.exit(1)
    }
  }
}

const builderArgs = ['electron-builder']
const publish = readOption('--publish', 'never')

if (readFlag('--dir')) {
  builderArgs.push('--dir')
} else if (msStoreTarget) {
  builderArgs.push('--win', 'appx')
} else if (readFlag('--win-portable')) {
  builderArgs.push('--win', 'portable')
} else if (readFlag('--win')) {
  builderArgs.push('--win')
} else if (readFlag('--mac')) {
  builderArgs.push('--mac')
} else if (readFlag('--linux')) {
  builderArgs.push('--linux')
} else if (target === 'mac') {
  builderArgs.push('--mac')
} else if (target === 'win') {
  builderArgs.push('--win')
} else if (target === 'linux') {
  builderArgs.push('--linux')
}

if (!readFlag('--dir')) {
  builderArgs.push('--publish', publish)
}
for (const arch of ['--arm64', '--x64', '--ia32', '--universal']) {
  if (readFlag(arch)) builderArgs.push(arch)
}

const macDeveloperIdSign = wantsMacDeveloperIdSign(childEnv) && macBuild

let builderConfig = null

if (storeBuild || msStoreTarget) {
  const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
  builderConfig = {
    ...pkg.build,
    // Keep display name "MediaChips" for Store listings; differentiate artifacts.
    productName: pkg.build.productName || 'MediaChips',
    files: [
      ...(pkg.build.files || []),
      '!packages/plugin-adult/**',
      '!node_modules/@mediachips/plugin-adult/**',
      '!api/plugins/adult/**',
      '!api/routes/Scraper.routes.js',
      '!api/controllers/Scraper.controller.js',
      '!api/services/theporndbApi.js',
      '!api/services/sceneScraperMarkers.js',
    ],
  }

  if (msStoreTarget) {
    builderConfig.win = {
      ...(pkg.build.win || {}),
      target: ['appx'],
      artifactName: '${productName}.v${version}.Windows.Store.${ext}',
    }
    builderConfig.appx = {
      ...(pkg.build.appx || {}),
      applicationId: pkg.build.appx?.applicationId || 'mediaChips',
      displayName: pkg.build.appx?.displayName || 'mediaChips',
      publisherDisplayName: pkg.build.appx?.publisherDisplayName || 'Vitaly Krivoshei',
      identityName: pkg.build.appx?.identityName || '38214VitalyKrivoshei.mediaChips',
      artifactName: '${productName}.v${version}.Windows.Store.${ext}',
    }
  } else if (storeBuild) {
    // Non-AppX store/SFW artifacts (e.g. smoke NSIS/dir) — mark in filename.
    if (builderConfig.win) {
      builderConfig.win = {
        ...builderConfig.win,
        artifactName: '${productName}.v${version}.Windows.StoreChannel.Installer.${ext}',
      }
    }
    if (builderConfig.portable) {
      builderConfig.portable = {
        ...builderConfig.portable,
        artifactName: '${productName}.v${version}.Windows.StoreChannel.Portable.${ext}',
      }
    }
    if (builderConfig.mac) {
      builderConfig.mac = {
        ...builderConfig.mac,
        artifactName: '${productName}.v${version}.Mac.StoreChannel.${arch}.${ext}',
      }
    }
    if (builderConfig.dmg) {
      builderConfig.dmg = {
        ...builderConfig.dmg,
        artifactName: '${productName}.v${version}.Mac.StoreChannel.${arch}.${ext}',
      }
    }
    if (builderConfig.linux) {
      builderConfig.linux = {
        ...builderConfig.linux,
        artifactName: '${productName}.v${version}.Linux.StoreChannel.AppImage',
      }
    }
  }
}

if (macDeveloperIdSign) {
  const pkg = builderConfig
    ? null
    : JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
  builderConfig = applyMacDeveloperIdSigning(builderConfig || {...pkg.build}, childEnv)
  console.log('[dist] macOS Developer ID signing enabled (MEDIA_CHIPS_MAC_SIGN / CSC_*)')
  if (!hasAppleNotarizeCredentials(childEnv)) {
    console.warn('[dist] Apple notarization env vars missing — build will sign but skip notarize')
  }
}

// Explicit architectures on individual mac targets otherwise override CLI flags.
const requestedMacArchs = ['arm64', 'x64', 'universal'].filter(arch => readFlag(`--${arch}`))
if (target === 'mac' && requestedMacArchs.length) {
  const config = builderConfig || JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).build
  const targets = Array.isArray(config.mac?.target) ? config.mac.target : [config.mac?.target || 'dmg']
  builderConfig = {...config, mac: {...config.mac, target: targets.map(item => ({
    ...(typeof item === 'string' ? {target: item} : item), arch: requestedMacArchs,
  }))}}
}

if (builderConfig) {
  const configDir = join(root, '.cache')
  mkdirSync(configDir, {recursive: true})
  const configName = msStoreTarget
    ? 'electron-builder.msstore.json'
    : storeBuild
      ? 'electron-builder.store.json'
      : macDeveloperIdSign ? 'electron-builder.mac-sign.json' : 'electron-builder.dist.json'
  const configPath = join(configDir, configName)
  writeFileSync(configPath, JSON.stringify(builderConfig, null, 2))
  builderArgs.push('--config', configPath)
}

run('npx', builderArgs, childEnv)
