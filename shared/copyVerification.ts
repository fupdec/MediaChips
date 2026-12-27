export type CopyFingerprintMethod = 'oshash' | 'sha256'
export type CopyVerificationMethod = CopyFingerprintMethod | 'mapped'
/** Library preference; absent and '0' both mean bounded oshash comparison. */
export const COPY_SHA256_SETTING = 'copyVerificationSha256'
