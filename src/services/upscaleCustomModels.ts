import {ref} from 'vue'
import {typedApi} from '@/services/typedApi'
import {CUSTOM_UPSCALE_IMPORT_EXTENSIONS, type CustomUpscaleModelInfo, type CustomUpscaleModelProblem} from '@shared/upscaleCustomModels'
import type {UpscaleCatalogModelStatus} from '@shared/upscaleModelCatalog'

/** Shared by the settings section and the upscale dialog so an import or download shows up in both. */
export const customUpscaleModels = ref<CustomUpscaleModelInfo[]>([])
export const customUpscaleModelsDir = ref('')
export const customUpscaleModelsLoaded = ref(false)
export const upscaleCatalogStatus = ref<Record<string, UpscaleCatalogModelStatus>>({})

export const CUSTOM_UPSCALE_ACCEPT = CUSTOM_UPSCALE_IMPORT_EXTENSIONS.join(',')

const POLL_MS = 1000
let pollTimer: ReturnType<typeof setTimeout> | null = null

function applyCatalog(catalog: UpscaleCatalogModelStatus[]) {
  upscaleCatalogStatus.value = Object.fromEntries(catalog.map((status) => [status.key, status]))
  schedulePoll()
}

/** Polls only while a catalog download runs, so its progress bar moves without a socket. */
function schedulePoll() {
  if (pollTimer || !Object.values(upscaleCatalogStatus.value).some((status) => status.downloading)) return
  pollTimer = setTimeout(() => {
    pollTimer = null
    void loadCustomUpscaleModels().catch(() => {})
  }, POLL_MS)
}

export async function loadCustomUpscaleModels(): Promise<void> {
  const {data} = await typedApi.listUpscaleCustomModels()
  customUpscaleModels.value = data.models
  customUpscaleModelsDir.value = data.dir
  customUpscaleModelsLoaded.value = true
  applyCatalog(data.catalog)
}

export async function downloadUpscaleCatalogModel(key: string): Promise<void> {
  const {data} = await typedApi.downloadUpscaleCatalogModel(key)
  applyCatalog(data.catalog)
}

export async function deleteUpscaleCatalogModel(key: string): Promise<void> {
  const {data} = await typedApi.deleteUpscaleCatalogModel(key)
  applyCatalog(data.catalog)
}

export type CustomUpscaleImportResult = {imported: string[]; errors: Array<{file: string; message: string}>}

/** `.bin` goes first so a pair never shows up as "missing .bin" between the two uploads. */
export function orderCustomUpscaleUploads<T extends {name: string}>(files: T[]): T[] {
  const rank = (name: string) => name.toLowerCase().endsWith('.bin') ? 0 : name.toLowerCase().endsWith('.param') ? 1 : 2
  return [...files].sort((a, b) => rank(a.name) - rank(b.name))
}

export async function importCustomUpscaleModels(files: File[]): Promise<CustomUpscaleImportResult> {
  const result: CustomUpscaleImportResult = {imported: [], errors: []}
  for (const file of orderCustomUpscaleUploads(files)) {
    try {
      const {data} = await typedApi.uploadUpscaleCustomModel(file)
      result.imported.push(...data.ids.filter((id) => !result.imported.includes(id)))
      customUpscaleModels.value = data.models
    } catch (error: any) {
      result.errors.push({file: file.name, message: error?.response?.data?.message || error?.message || String(error)})
    }
  }
  return result
}

export async function removeCustomUpscaleModel(id: string): Promise<void> {
  const {data} = await typedApi.deleteUpscaleCustomModel(id)
  customUpscaleModels.value = data.models
}

export function customUpscaleProblemKey(problem: CustomUpscaleModelProblem): string {
  return `upscale_models.problem_${problem}`
}

export function formatModelSizeMb(bytes: number): string {
  const mb = bytes / 1024 / 1024
  return mb >= 10 ? String(Math.round(mb)) : mb.toFixed(1)
}
