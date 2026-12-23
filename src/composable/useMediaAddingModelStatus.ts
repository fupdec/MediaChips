import {computed, reactive} from 'vue'
import {typedApi} from '@/services/typedApi'
import {isModelStatusReady, type ModelDownloadKind} from '@/services/modelDownloadConsent'

/** Which AI models the enhancement of added files would have to download first. */
export function useMediaAddingModelStatus() {
  const statuses = reactive<Record<ModelDownloadKind, string>>({
    faceDetect: 'unknown',
    faceEmbed: 'unknown',
    clip: 'unknown',
  })

  const load = async (kind: ModelDownloadKind, request: () => Promise<{data?: {status?: string}}>) => {
    try {
      statuses[kind] = (await request()).data?.status || 'unknown'
    } catch (error) {
      console.error(`Error checking ${kind} model status:`, error)
      statuses[kind] = 'unknown'
    }
  }

  const refreshModels = async () => {
    await Promise.all([
      load('faceDetect', () => typedApi.getFaceModelStatus()),
      load('faceEmbed', () => typedApi.getFaceEmbedModelStatus()),
      load('clip', () => typedApi.getClipModelStatus()),
    ])
  }

  /** An unknown status is not reported as missing: the check may still be running. */
  const missingModels = computed(() => {
    const missing = (kind: ModelDownloadKind) => statuses[kind] !== 'unknown'
      && statuses[kind] !== 'loading' && !isModelStatusReady(statuses[kind])
    return {faceDetect: missing('faceDetect'), faceEmbed: missing('faceEmbed'), clip: missing('clip')}
  })

  return {missingModels, refreshModels}
}
