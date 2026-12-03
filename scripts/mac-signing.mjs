/**
 * Optional macOS Developer ID + notarize overrides for electron-builder.
 * Community default remains ad-hoc (`identity: "-"` in package.json).
 * See build/mac-signing.env.example.
 */
import {existsSync, readFileSync} from 'fs'
import {join} from 'path'
import {parseEnv} from 'util'

/**
 * `MEDIA_CHIPS_MAC_SIGN=0` forces a quick ad-hoc build (no Developer ID, no wait for notarization)
 * even when signing settings exist.
 * @param {NodeJS.ProcessEnv} env
 */
function signingDisabled(env) {
  return String(env.MEDIA_CHIPS_MAC_SIGN || '').trim() === '0'
}

/** @param {NodeJS.ProcessEnv} [env] */
export function wantsMacDeveloperIdSign(env = process.env) {
  if (signingDisabled(env)) return false
  if (String(env.MEDIA_CHIPS_MAC_SIGN || '').trim() === '1') return true
  if (String(env.CSC_LINK || '').trim()) return true
  if (String(env.CSC_NAME || '').trim()) return true
  return false
}

/** @param {NodeJS.ProcessEnv} [env] */
export function hasAppleNotarizeCredentials(env = process.env) {
  if (env.APPLE_ID && env.APPLE_APP_SPECIFIC_PASSWORD && env.APPLE_TEAM_ID) return true
  if (env.APPLE_API_KEY && env.APPLE_API_KEY_ID && env.APPLE_API_ISSUER) return true
  if (env.APPLE_KEYCHAIN_PROFILE) return true
  return false
}

/**
 * Drop ad-hoc identity and enable hardened runtime + entitlements.
 * @param {Record<string, unknown>} config electron-builder config (`package.json` → `build`)
 * @param {NodeJS.ProcessEnv} [env]
 */
export function applyMacDeveloperIdSigning(config, env = process.env) {
  const {identity: _adhocIdentity, ...macRest} = /** @type {Record<string, unknown>} */ (config.mac || {})
  const mac = {
    ...macRest,
    hardenedRuntime: true,
    gatekeeperAssess: false,
    entitlements: 'build/entitlements.mac.plist',
    entitlementsInherit: 'build/entitlements.mac.plist',
  }
  const cscName = String(env.CSC_NAME || '').trim()
  if (cscName) {
    mac.identity = cscName
  }
  // Omit identity → electron-builder picks "Developer ID Application: …" from Keychain / CSC_LINK.
  return {...config, mac}
}

/** Local, gitignored signing settings for `npm run dist -- --mac` on a developer Mac. */
export const LOCAL_MAC_SIGNING_ENV = 'build/mac-signing.env'

/**
 * Merge `build/mac-signing.env` into `env`. Values already set in the shell win, so CI secrets and
 * one-off overrides are never replaced by the file.
 * @param {string} root repository root
 * @param {NodeJS.ProcessEnv} env
 * @returns {{env: NodeJS.ProcessEnv, loaded: boolean}}
 */
export function withLocalMacSigningEnv(root, env) {
  const file = join(root, LOCAL_MAC_SIGNING_ENV)
  // Skip the file entirely: its CSC_NAME / APPLE_* values would make electron-builder sign or notarize.
  if (signingDisabled(env) || !existsSync(file)) return {env, loaded: false}
  const fromFile = parseEnv(readFileSync(file, 'utf8'))
  const merged = {...env}
  for (const [key, value] of Object.entries(fromFile)) {
    if (!String(merged[key] ?? '').trim()) merged[key] = value
  }
  return {env: merged, loaded: true}
}
