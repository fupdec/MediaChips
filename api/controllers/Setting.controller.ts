import {setAutomaticAssets} from '../services/nas/automaticAssets'
import type { ApiDb } from '../types/db'
import { HttpError, sendControllerError, sendOk, paramString } from '../types/errors'
import type { ApiRequest, ApiResponse } from '../types/http'

import { createSettingsRepository } from '../db/repositories/settings'
import { getAuthService } from '../../app/server/authRegistry'
import { applyLanAccessChange, isLanAccessEnabled, isLanAccessEnvLocked } from '../../app/server/lanAccess'
import { isGlobalAppConfigKey } from '../../shared/appGlobalConfig'
import { getAppConfigPath } from '../utils/appConfigPath'
import { loadConfigFile, saveConfigFile } from '../../app/server/configFile'
import { hashPassword } from '../utils/passwordHash'

export default function (db: ApiDb) {
  const settingsRepo = createSettingsRepository(db.drizzle)

  const findAll = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const authService = getAuthService()
      const data = settingsRepo.findAll()
      const settings = await authService.loadSecuritySettings()
      const sanitized = authService.sanitizeSettingRows(
        data as Parameters<typeof authService.sanitizeSettingRows>[0],
        settings.passwordProtection,
        authService.isRequestAuthenticated(req),
      )
      sendOk(res, sanitized)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  }

  const findOne = async function (req: ApiRequest, res: ApiResponse) {
    try {
      const authService = getAuthService()
      const data = settingsRepo.findByOption(paramString(req.params.option))
      const settings = await authService.loadSecuritySettings()
      const sanitized = authService.sanitizeSettingRow(
        (data ?? null) as Parameters<typeof authService.sanitizeSettingRow>[0],
        settings.passwordProtection,
        authService.isRequestAuthenticated(req),
      )
      sendOk(res, sanitized)
    } catch (err: unknown) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  }

  const update = async function (req: ApiRequest, res: ApiResponse) {
    const option = paramString(req.params.option)

    try {
      if (option === 'nasAutoAssets') {
        if (!['0', '1'].includes(req.body.value)) throw new HttpError(400, 'Invalid NAS setting')
        setAutomaticAssets(db, req.body.value === '1')
        return sendOk(res, {option, value: req.body.value})
      }
      if (isGlobalAppConfigKey(option)) {
        const value = String(req.body.value)

        if (value === '') {
          settingsRepo.upsertByOption(option, '')
          return sendOk(res, [1])
        }

        if (option === 'allowLanAccess') {
          if (isLanAccessEnvLocked()) {
            throw new HttpError(409, 'LAN access is controlled by MEDIA_CHIPS_ALLOW_LAN environment variable')
          }

          const enabled = value === '1' || req.body.value === 1 || req.body.value === true
          if (enabled) {
            const protection = settingsRepo.findByOption('passwordProtection')?.value
            const phrase = settingsRepo.findByOption('phrase')?.value
            if (protection !== '1' || !phrase) {
              throw new HttpError(409, 'Set a password before enabling network access')
            }
          }
          await applyLanAccessChange(enabled)
        } else {
          const configPath = getAppConfigPath()
          const loaded = loadConfigFile(configPath)
          if (!loaded.config) {
            throw new HttpError(500, 'Failed to load application config')
          }

          loaded.config[option] = value
          saveConfigFile(configPath, loaded.config)

          const globalConfig = global as { serverConfig?: Record<string, unknown> }
          if (globalConfig.serverConfig) {
            globalConfig.serverConfig[option] = value
          }
        }

        settingsRepo.upsertByOption(option, '')
        return sendOk(res, [1])
      }

      const isPasswordOption = option === 'phrase' || option === 'passwordProtection'
      const previousValue = isPasswordOption ? settingsRepo.findByOption(option)?.value ?? '' : ''

      if (option === 'phrase') {
        // Always hash, even if the client sends something hash-shaped.
        const plain = String(req.body.value ?? '')
        if (plain === '' && (settingsRepo.findByOption('passwordProtection')?.value === '1' || isLanAccessEnabled())) {
          throw new HttpError(409, 'A password is required while protection or network access is on')
        }
        settingsRepo.upsertByOption(option, plain === '' ? '' : await hashPassword(plain))
      } else {
        if (option === 'passwordProtection') {
          const turningOn = req.body.value === '1' || req.body.value === 1 || req.body.value === true
          const turningOff = req.body.value === '0' || req.body.value === 0 || req.body.value === false
          if (turningOn && !settingsRepo.findByOption('phrase')?.value) {
            throw new HttpError(409, 'Set a password before enabling password protection')
          }
          if (turningOff && isLanAccessEnabled()) {
            throw new HttpError(409, 'Password protection must stay on while network access is enabled')
          }
        }
        settingsRepo.upsertByOption(option, req.body.value)
      }

      if (isPasswordOption) {
        const authService = getAuthService()
        authService.invalidateSettingsCache()
        // A session from before the change must not outlive it. Saving the same switch value
        // again is not a change; a new password always is.
        if (option === 'phrase' || String(req.body.value ?? '') !== String(previousValue)) {
          authService.revokeOtherSessions(req)
        }
      }

      sendOk(res, [1])
    } catch (err) {
      sendControllerError(res, err, 'Some error occurred while retrieving media.')
    }
  }

  return {
    findAll,
    findOne,
    update,
  }
}
