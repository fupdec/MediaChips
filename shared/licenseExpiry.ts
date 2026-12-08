/** The licensing API uses 0000-00-00 for lifetime licenses. Missing dates fail closed. */
export function isLicenseExpiryValid(expiry: unknown, now = Date.now()): boolean {
  return typeof expiry === 'string' && (expiry === '0000-00-00'
    || (/^\d{4}-\d{2}-\d{2}$/.test(expiry) && expiry >= new Date(now).toISOString().slice(0, 10)))
}
