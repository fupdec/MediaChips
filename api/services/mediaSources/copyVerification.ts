import type {ApiDb} from '../../types/db'
import {createSettingsRepository} from '../../db/repositories/settings'
import {COPY_SHA256_SETTING, type CopyFingerprintMethod} from '../../../shared/copyVerification'

export function copyVerificationMethod(db: ApiDb): CopyFingerprintMethod {
  return createSettingsRepository(db.drizzle).findByOption(COPY_SHA256_SETTING)?.value === '1' ? 'sha256' : 'oshash'
}
