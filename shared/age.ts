/**
 * Full years since a birth date stored as `YYYY-MM-DD` (month/day parts may be missing:
 * `YYYY-MM` or `YYYY`). Returns null for unparseable or future dates.
 */
export function calculateAge(birthDate: unknown, now: Date = new Date()): number | null {
  const match = /^(\d{4})(?:-(\d{2}))?(?:-(\d{2}))?/.exec(String(birthDate ?? '').trim())
  if (!match) return null
  const year = Number(match[1])
  const month = match[2] ? Number(match[2]) : 1
  const day = match[3] ? Number(match[3]) : 1
  if (month < 1 || month > 12 || day < 1 || day > 31) return null

  let age = now.getFullYear() - year
  if (now.getMonth() + 1 < month || (now.getMonth() + 1 === month && now.getDate() < day)) age -= 1
  return age >= 0 && age <= 150 ? age : null
}
