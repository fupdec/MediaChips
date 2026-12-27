import fs from 'fs'
import path from 'path'
import os from 'os'
import {createCipheriv, createDecipheriv, randomBytes} from 'crypto'
import {NasError} from './errors'
import {writeFileDurably} from '../../utils/durableWrite'

export type NasCredentials = {password?: string; privateKey?: string; passphrase?: string}

/** Host-local vault, deliberately outside libraries, backups and static assets. */
export function createNasCredentialStore(directory = path.join(
  process.env.MEDIA_CHIPS_DATA_DIR || process.app_folder || path.join(os.homedir(), '.mediachips'), 'nas-secrets',
)) {
  const ensureDirectory = () => {
    fs.mkdirSync(directory, {recursive: true, mode: 0o700})
    const stat = fs.lstatSync(directory)
    if (!stat.isDirectory()) throw new NasError('secret_store', 'Invalid credential directory.')
    if (process.platform !== 'win32' && (stat.mode & 0o077)) fs.chmodSync(directory, 0o700)
  }
  const key = () => {
    ensureDirectory()
    const configured = process.env.MEDIA_CHIPS_NAS_SECRET_KEY
    if (configured) {
      const bytes = Buffer.from(configured, 'base64')
      if (bytes.length !== 32) throw new NasError('secret_store', 'NAS secret key must be 32 bytes encoded as base64.')
      return bytes
    }
    const filename = path.join(directory, 'master.key')
    const stat = fs.lstatSync(filename, {throwIfNoEntry: false})
    if (stat && (!stat.isFile() || stat.nlink !== 1)) throw new NasError('secret_store', 'Invalid credential key file.')
    if (stat && process.platform !== 'win32' && (stat.mode & 0o077)) fs.chmodSync(filename, 0o600)
    // A key file cut short by a crash right after it was created protects nothing yet: no
    // credential could have been saved with it. Any other mismatch is reported, never replaced.
    if (fs.existsSync(filename) && fs.statSync(filename).size !== 32
      && !fs.readdirSync(directory).some(name => name.endsWith('.enc'))) fs.rmSync(filename, {force: true})
    if (!fs.existsSync(filename)) {
      try { writeFileDurably(filename, randomBytes(32), {mode: 0o600, exclusive: true}) }
      catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error }
    }
    const bytes = fs.readFileSync(filename)
    if (bytes.length !== 32) throw new NasError('secret_store', 'NAS secret storage is unavailable.')
    return bytes
  }
  const filename = (id: string) => {
    if (!/^[0-9a-f-]{36}$/i.test(id)) throw new NasError('secret_store', 'Invalid credential reference.')
    return path.join(directory, `${id}.enc`)
  }
  return {
    get(id: string): NasCredentials {
      try {
        const content = fs.readFileSync(filename(id))
        const decipher = createDecipheriv('aes-256-gcm', key(), content.subarray(0, 12))
        decipher.setAuthTag(content.subarray(12, 28))
        return JSON.parse(Buffer.concat([decipher.update(content.subarray(28)), decipher.final()]).toString())
      } catch { throw new NasError('credentials_required', 'Re-enter the NAS password or SSH key on this computer.', 409) }
    },
    set(id: string, credentials: NasCredentials) {
      const iv = randomBytes(12)
      const cipher = createCipheriv('aes-256-gcm', key(), iv)
      const encrypted = Buffer.concat([cipher.update(JSON.stringify(credentials)), cipher.final()])
      const target = filename(id)
      writeFileDurably(target, Buffer.concat([iv, cipher.getAuthTag(), encrypted]), {mode: 0o600})
    },
    has(id: string): boolean { return fs.existsSync(filename(id)) },
    delete(id: string) { fs.rmSync(filename(id), {force: true}) },
  }
}
export type NasCredentialStore = ReturnType<typeof createNasCredentialStore>
