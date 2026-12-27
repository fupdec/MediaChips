import {ref} from 'vue'
import {useI18n} from 'vue-i18n'
import {useAppStore} from '@/stores/app'
import {setNotification} from '@/services/notificationService'

const enabled = ref<boolean>()
const busy = ref(false)
let revision = 0

export function useNasAutoAssets() {
  const {t} = useI18n()
  const app = useAppStore()
  const report = () => setNotification({type: 'error', title: t('background_tasks.nasAssets'), text: t('common.error')})

  async function load() {
    const request = ++revision
    enabled.value = undefined
    try {
      const {typedApi} = await import('@/services/typedApi')
      const {data} = await typedApi.getSettings()
      if (request === revision) enabled.value = data.find(row => row.option === 'nasAutoAssets')?.value !== '0'
    } catch { if (request === revision) report() }
  }

  async function save(value: boolean) {
    if (busy.value) return
    busy.value = true
    const library = app.dbPath
    try {
      const {typedApi} = await import('@/services/typedApi')
      if (library !== app.dbPath) return
      await typedApi.putSetting('nasAutoAssets', value ? '1' : '0')
      if (library === app.dbPath) {
        revision++
        enabled.value = value
      }
    } catch { report() }
    finally { busy.value = false }
  }

  return {enabled, busy, load, save}
}
