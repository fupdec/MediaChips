export function decodePathSegment(segment: string): string {
  try { return decodeURIComponent(segment) } catch { return segment }
}

/** Display only. Keep local percent signs, web links and opaque legacy Drive IDs intact. */
export function formatDisplayPath(value: string | null | undefined, sourceName?: string | null): string {
  const raw = value ?? ''
  const match = /^((?:nas|gdrive|dropbox|onedrive|smb|sftp|ftp|webdav|file):\/\/)([^/?#]*)(\/[^?#]*)/i.exec(raw)
  if (!match) return raw
  const [, scheme, authority, path] = match
  const root = sourceName?.trim() || scheme + authority
  const decoded = path.split('/').map(decodePathSegment).join('/')
  return root + (sourceName?.trim() ? decoded.replace(/^\/+/, '/') : decoded)
}
