import type {ApiDb} from '../types/db'
import path from 'path'
import {lstat, rmdir, unlink} from 'fs/promises'
import {getFaceModelsRoot} from './faceOrtRuntime'
import {runLibraryBackgroundTask} from './libraryMaintenance'

/** Where the removed Local AI feature kept its Qwen model (about 1 GB). */
export const LEGACY_LANGUAGE_MODEL_DIR = 'qwen25-1_5b-instruct'
export const LEGACY_LANGUAGE_MODEL_FILE = 'qwen2.5-1.5b-instruct-q4_k_m.gguf'

const DEFAULT_SCHEDULE_DELAY_MS = 5000

const errorCode = (error: unknown) => (error as NodeJS.ErrnoException)?.code

/**
 * Deletes only the files the app itself wrote (the model and its interrupted download),
 * then the folder if nothing else is in it. Returns the number of freed bytes.
 */
export async function removeLegacyLanguageModel(modelsRoot: string): Promise<number> {
  const dir = path.join(modelsRoot, LEGACY_LANGUAGE_MODEL_DIR)
  try {
    // A linked folder points outside managed storage, so its contents are not ours to delete.
    if (!(await lstat(dir)).isDirectory()) return 0
  } catch (error: unknown) {
    if (errorCode(error) === 'ENOENT') return 0
    throw error
  }

  let freed = 0
  for (const name of [LEGACY_LANGUAGE_MODEL_FILE, `${LEGACY_LANGUAGE_MODEL_FILE}.download`]) {
    const file = path.join(dir, name)
    try {
      const {size} = await lstat(file)
      await unlink(file)
      freed += size
    } catch (error: unknown) {
      if (errorCode(error) !== 'ENOENT') throw error
    }
  }

  try {
    await rmdir(dir)
  } catch (error: unknown) {
    if (!['ENOENT', 'ENOTEMPTY', 'EEXIST'].includes(errorCode(error) ?? '')) throw error
  }
  return freed
}

/**
 * Runs on every start without a "done" flag: the check is one lstat, a locked file is retried
 * next time, and a model brought back by an older app version is removed as well.
 */
export function scheduleLegacyLanguageModelCleanup(db: ApiDb, delayMs = DEFAULT_SCHEDULE_DELAY_MS): void {
  const timer = setTimeout(() => {
    void runLibraryBackgroundTask(async () => {
      const freed = await removeLegacyLanguageModel(getFaceModelsRoot(db))
      if (freed) console.log(`Removed the unused Local AI model (${Math.round(freed / 1024 / 1024)} MB)`)
    }).catch((error: unknown) => {
      console.warn('Local AI model cleanup failed:', error)
    })
  }, delayMs)
  timer.unref?.()
}
