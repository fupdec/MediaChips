import {computed} from 'vue'
import {useRouter} from 'vue-router'
import {isSfwBuild} from '@shared/buildFlags'
import {useAppStore} from '@/stores/app'
import {useDialogsStore} from '@/stores/dialogs'
import {getDefaultMediaTypeId} from '@/utils/mediaType'
import {mediaTypePath} from '@/composable/useLibraryNavItems'
import {activeTrialDaysLeft} from '@/composable/useWhatsNew'
import {getSeenFeatureHints, markFeatureHintSeen} from '@/services/featureHintPreferences'
import {
  highlightSeenKey,
  pickHomeHighlights,
  type WhatsNewHighlight,
} from '@/services/whatsNewHighlights'

/** Highlight cards on Home plus the shared "open the feature" action used by the dialog too. */
export function useWhatsNewHighlights() {
  const appStore = useAppStore()
  const dialogsStore = useDialogsStore()
  const router = useRouter()

  const trialDaysLeft = computed(() => activeTrialDaysLeft())

  const homeHighlights = computed(() => pickHomeHighlights({
    currentVersion: appStore.appVersion,
    isSfw: isSfwBuild(),
    trialDaysLeft: trialDaysLeft.value,
    seenHintIds: getSeenFeatureHints(appStore.config),
  }))

  async function dismissHighlight(card: WhatsNewHighlight) {
    await markFeatureHintSeen(highlightSeenKey(card.id))
  }

  /** Opens the feature and retires the card from Home. */
  function runHighlight(card: WhatsNewHighlight) {
    if (card.action.kind === 'route') {
      void router.push(card.action.to)
    } else if (card.action.kind === 'media') {
      const mediaTypeId = getDefaultMediaTypeId(appStore.mediaTypes)
      void router.push(mediaTypeId ? mediaTypePath(mediaTypeId) : '/media')
    } else if (card.action.kind === 'libraryActions') {
      dialogsStore.libraryActions = true
    } else {
      dialogsStore.openPaywall(null)
    }
    void dismissHighlight(card)
  }

  return {trialDaysLeft, homeHighlights, dismissHighlight, runHighlight}
}
