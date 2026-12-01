import {onBeforeUnmount, onMounted} from 'vue'
import {useAutoSceneScrapeBatch} from '@mediachips/plugin-adult/composables/useAutoSceneScrapeBatch'
import {onMediaAdded} from '@/composable/mediaAddedSync'
import {usePluginsStore} from '@/stores/plugins'

/**
 * Opt-in: look freshly imported videos up on the scene database as soon as they are added.
 * The decision (setting, configured key, adult plugin) lives in `runForNewMedia`; builds
 * without the adult plugin get a stub that has no such function, so this stays a no-op there.
 */
export function useAutoIdentifyNewMedia() {
  const {runForNewMedia} = useAutoSceneScrapeBatch() as {
    runForNewMedia?: (ids: number[]) => Promise<void>
  }
  const pluginsStore = usePluginsStore()
  let unsubscribe: (() => void) | undefined

  onMounted(() => {
    if (typeof runForNewMedia !== 'function') return
    unsubscribe = onMediaAdded(async (ids) => {
      if (!pluginsStore.isAdultEnabled) return
      await runForNewMedia(ids)
    })
  })

  onBeforeUnmount(() => unsubscribe?.())
}
