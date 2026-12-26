export const isRootedLocalPath = (path: string) => /^(?:\/|[a-z]:[\\/]|\\\\)/i.test(path)

export function parentFolder(path: string) {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  if (index < 0) return ''
  const parent = path.slice(0, index)
  // "/file" and "C:\file" sit in a root, which keeps its separator.
  return !parent || /^[a-z]:$/i.test(parent) ? path.slice(0, index + 1) : parent
}

export function joinFolder(folder: string, name: string) {
  if (!folder) return name
  return folder.replace(/[/\\]+$/, '') + (folder.includes('\\') ? '\\' : '/') + name
}
