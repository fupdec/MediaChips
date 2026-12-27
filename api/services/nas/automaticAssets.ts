import type {ApiDb} from '../../types/db'
import {createSettingsRepository} from '../../db/repositories/settings'
import {pinSourceDb} from '../mediaSources/context'
import {forgetBackgroundRun} from '../backgroundTasks'

const controllers = new WeakMap<object, AbortController>()

// Requests and periodic scans may use different wrappers around the same library.
export function automaticAssetsSignal(db: ApiDb) {
  const current = pinSourceDb(db).db
  let controller = controllers.get(current.sqlite)
  if (!controller) {
    controller = new AbortController()
    if (createSettingsRepository(current.drizzle).findByOption('nasAutoAssets')?.value === '0') controller.abort()
    controllers.set(current.sqlite, controller)
  }
  return controller.signal
}

export function setAutomaticAssets(db: ApiDb, enabled: boolean) {
  const current = pinSourceDb(db).db
  createSettingsRepository(current.drizzle).upsertByOption('nasAutoAssets', enabled ? '1' : '0')
  const controller = controllers.get(current.sqlite)
  if (enabled) {
    if (controller?.signal.aborted) controllers.delete(current.sqlite)
  } else {
    controller?.abort()
    forgetBackgroundRun('nasAssets')
  }
}
