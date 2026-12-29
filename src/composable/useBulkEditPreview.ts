import {onScopeDispose, ref, shallowRef, watch, type Ref} from 'vue'
import {libraryActionsApi} from '@/services/typedApi/libraryActions'
import {getErrorResponseData} from '@/types/vue'
import type {LibraryActionPreview, LibraryActionStep} from '@shared/libraryActions'

const PREVIEW_DELAY_MS = 400

/** What the draft will do to the selected cards, worked out by the server while the draft is being edited. */
export function useBulkEditPreview(steps: Readonly<Ref<LibraryActionStep[]>>, selection: () => number[]) {
  const preview = shallowRef<LibraryActionPreview | null>(null)
  const checking = ref(false)
  const error = ref('')

  let timer: ReturnType<typeof setTimeout> | undefined
  let controller: AbortController | null = null

  function stop() {
    clearTimeout(timer)
    controller?.abort()
    controller = null
  }

  async function load() {
    const current = controller = new AbortController()
    try {
      const result = await libraryActionsApi.preview({scope: {ids: selection().map(Number)}, steps: steps.value}, current.signal)
      if (current === controller) preview.value = result
    } catch (cause) {
      if (current !== controller) return
      error.value = getErrorResponseData<{message?: string}>(cause)?.message || (cause instanceof Error ? cause.message : String(cause))
    } finally {
      if (current === controller) checking.value = false
    }
  }

  /** A prepared change belongs to one draft and works once, so any change drops it at once. */
  function refresh() {
    stop()
    preview.value = null
    error.value = ''
    checking.value = steps.value.length > 0 && selection().length > 0
    if (checking.value) timer = setTimeout(() => void load(), PREVIEW_DELAY_MS)
  }

  watch([() => JSON.stringify(steps.value), selection], refresh, {immediate: true})
  onScopeDispose(stop)

  return {preview, checking, error, refresh}
}
