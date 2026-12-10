/**
 * Keep the Add-media host (Drive/NAS/links sources) mounted for the whole remote
 * run and while Retry is still available. finish() clears `active`, and tearing
 * the host down then would onBeforeUnmount-release the run and wipe `retry`.
 */
export function shouldKeepMediaAddingHost(task: {
  active: boolean
  dialogProcess: boolean
  remoteImport: {retry: unknown} | null
}): boolean {
  if (!task.remoteImport) return false
  return task.active || task.dialogProcess || Boolean(task.remoteImport.retry)
}
