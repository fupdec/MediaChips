/**
 * Content-ready gate for cold start: catalogs block first paint; plugins and
 * machine-id start in parallel and must not delay `onContentReady`.
 */
export async function runBootstrapContentReady(options: {
  loadCatalogs: () => Promise<void>
  onContentReady: () => Promise<void> | void
  bootstrapPlugins?: () => Promise<void>
  ensureMachineId?: () => Promise<void>
}): Promise<{plugins: Promise<void>; machineId: Promise<void>}> {
  const plugins = options.bootstrapPlugins
    ? options.bootstrapPlugins().catch(() => undefined).then(() => undefined)
    : Promise.resolve()
  const machineId = options.ensureMachineId
    ? options.ensureMachineId().catch(() => undefined).then(() => undefined)
    : Promise.resolve()

  await options.loadCatalogs()
  await options.onContentReady()
  return {plugins, machineId}
}
