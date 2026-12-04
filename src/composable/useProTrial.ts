import {computed, onScopeDispose, ref} from 'vue'
import {useAppStore} from '@/stores/app'
import {readProAccessConfig} from '@/services/proAccessConfig'
import {isProTrialActive, trialClockNow} from '@shared/proAccess'

/** Refresh badges while open; action checks always use the current clock. */
export function useProTrial() {
  const app = useAppStore()
  const now = ref(Date.now())
  const timer = setInterval(() => { now.value = Date.now() }, 30_000)
  onScopeDispose(() => clearInterval(timer))
  const check = (time: number) => {
    const config = readProAccessConfig(app.config)
    return isProTrialActive(config.proTrialStartedAt, trialClockNow(config.proTrialLastSeenAt, time))
  }
  return {now, active: computed(() => check(now.value)), isActive: () => check(Date.now())}
}
