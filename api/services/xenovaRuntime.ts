/** Lazy Transformers.js loader so tests can stub the runtime without a real download. */
export function requireXenovaTransformers(): typeof import('@xenova/transformers') {
  return require('@xenova/transformers')
}
