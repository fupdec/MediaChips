/** Shared copy when a local ML model is missing and the server must not download it. */
export function missingLocalModelError(modelLabel: string): Error {
  return new Error(
    `${modelLabel} is not downloaded. Confirm the download in the app, or install the model files manually.`,
  )
}

export type XenovaEnvLike = {
  cacheDir?: string
  localModelPath?: string
  allowRemoteModels?: boolean
  allowLocalModels?: boolean
}

/** Point Transformers.js at local files. Remote download stays off unless the caller opted in. */
export function applyXenovaModelEnv(
  env: XenovaEnvLike,
  options: {cacheDir: string; localModelPath: string; allowRemote: boolean},
) {
  env.cacheDir = options.cacheDir
  env.localModelPath = options.localModelPath
  env.allowLocalModels = true
  env.allowRemoteModels = Boolean(options.allowRemote)
}
